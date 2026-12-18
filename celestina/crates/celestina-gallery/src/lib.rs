//! The gallery of `celestina-app`: one window, a scroll area and one labelled
//! section per control of the suite's app base, each with its states side by
//! side. It is a development tool, not a product: its strings are English
//! and nothing in it is translated.
//!
//! ```text
//! gallery [--exit-after SECONDS] [--page NAME] [--focus NAME] [--flip MILLISECONDS]
//!         [--open-menu] [--open-dialog] [--open-notice info|error] [--metrics]
//!         [--graph-glide on|off] [--layer-demo] [--drop-demo]
//! ```
//!
//! `--exit-after SECONDS` closes the window after that long (the smoke phase
//! `appwindow` uses it); `--page NAME` opens the window scrolled to the
//! section NAME (a section that fits in the first view moves nothing);
//! `--focus NAME` gives the keyboard focus to the live control of the section
//! NAME, so a capture shows its focus ring; `--flip MILLISECONDS` turns every
//! toggle, check and mute on and off at that pace, so a capture shows their
//! motion. `--open-menu` opens the select's menu once the window is laid
//! out and `--open-dialog` opens the window with the dialog shown, so a
//! capture needs no keyboard; `--open-notice info|error` shows a notice of
//! that kind as the window opens (it stays four seconds); `--metrics` counts frame times and late
//! frames as the shell's `--metrics` does and prints the summary to
//! standard output as the window closes. `--graph-glide on|off` feeds the graph
//! section one sample a second, its curve gliding by one step after each
//! sample (`on`) or jumping (`off`), and shows that section alone: the
//! measure of the glide's cost. `--layer-demo` opens a 240×135 glass layer
//! at the bottom right of the focused output, 24 px from its edges; a click
//! on it closes it, and the gallery writes a line to standard error when it
//! opens and when it closes. Dragged, the layer drags the gallery's own
//! executable out as a file (`text/uri-list`) under a grey icon at half
//! opacity, and the gallery writes a line when the drag starts and ends.
//! `--drop-demo` makes the whole window a drop target of `text/uri-list`:
//! the gallery writes a line when a drag hovers it or leaves, and one line
//! per URI dropped, its bytes escaped.
//!
//! In each section the first control of a row is live: it takes the pointer
//! and the keyboard. The ones after it are posed in the state their caption
//! names and take nothing.
//!
//! The live select opens a context menu of outputs (a current choice, a
//! disabled one and a destructive action), on a click, Enter or Space, and so
//! does Ctrl+M from anywhere in the window. The gallery writes a line to
//! standard error when the shortcut opens the menu and when an item is
//! chosen, which the smoke phase `appwindow` counts.
//!
//! The dialog section's button opens a dialog (a text field, Cancel and a
//! main button) over the window, and so does Ctrl+D. Cancel and Escape close
//! it, and so does the main button or Enter in its field; the gallery writes
//! a line to standard error when it opens and when it closes.
//!
//! The notice section's two buttons show a notice, an informative one and an
//! error, over the window's lower edge.
#![forbid(unsafe_code)]

use std::{cell::OnceCell, collections::VecDeque, process::ExitCode, rc::Rc, time::Duration};

use celestina_app::{
    controls::{
        button, card, check_capsule, icon_button, icon_switch, icon_toggle, row, secret_text_field,
        section_label, segment_key, segmented, segmented_icons, select, slider, slider_mute_key,
        spinner, text_editor, text_field, thumbnail, thumbnail_height, treemap, usage_list,
        ButtonKind, ImageHandle, Label, SliderGlyph, SliderSpec, ThumbState, Tile, ToggleGlyph,
        Tone, UsageRow,
    },
    list::{list, ListOutcome, ListState, Rows},
    run, scroll_area, Anchoring, App, AppCx, FieldId, Glide, ImageCx, Key, LayerId, LayerOutput,
    LayerSpec, Margin, MenuItem, MenuItemKind, Notice, NoticeKind, Pose, ScrollState, SecretInput,
    Sender, Shortcut, TickCx, UiEvent, View, ViewCx, WindowOptions,
};
use celestina_paint::{shape::monotone, IconKey, Role, TextStyle, Weight};
use celestina_tokens::{size::WINDOW_MARGIN, spacing};
use celestina_ui::{view, DrawPart, DrawShape, Ink, KeyMods, ListKey};
use hematita_core::usage::layout::{squarify, Rect as LayoutRect};
use taffy::{AlignItems, JustifyContent};

/// The application id the compositor matches window rules and the smoke
/// phase's check with.
const APP_ID: &str = "org.celestina.Gallery";

/// The logical size the window opens at until the compositor configures
/// another: the size `celestina-wayland`'s `window` example opens at. No token
/// names a window size.
const OPEN_SIZE: (u32, u32) = (880, 640);

/// The sections: the name `--page` and `--focus` take and the label shown,
/// one per control of the identity direction's section 5.5.
const SECTIONS: [(&str, &str); 20] = [
    ("button", "Capsule button"),
    ("icon-button", "Icon button"),
    ("icon-toggle", "Icon toggle"),
    ("icon-label", "Icon labels"),
    ("check-capsule", "Check capsule"),
    ("slider", "Slider"),
    ("field", "Field"),
    ("select", "Select"),
    ("segmented", "Segmented control"),
    ("section-label", "Section label"),
    ("card", "Card"),
    ("row", "Row"),
    ("spinner", "Spinner"),
    ("thumbnail", "Thumbnail"),
    ("list", "Virtual list"),
    ("dialog", "Dialog"),
    ("notice", "Notice"),
    ("graph", "Graph"),
    ("usage", "Treemap and usage list"),
    ("editor", "Text editor"),
];

/// The size of the graph's box, and how many samples it shows (one a second:
/// the last minute). No token names them.
const GRAPH_SIZE: (f32, f32) = (480.0, 120.0);
const GRAPH_SAMPLES: usize = 60;

/// The graph's fill under its curve: the share of the curve's alpha.
const GRAPH_FILL_ALPHA: f32 = 0.14;

/// The width of the graph's curve.
const GRAPH_STROKE: f32 = 2.0;

/// The seed of the graph's samples, so two runs draw the same curve.
const GRAPH_SEED: u32 = 0x2545_f491;

/// The editor board's size and its editor. No token names the size.
const EDITOR_BOARD: (f32, f32) = (520.0, 320.0);
const GALLERY_EDITOR: celestina_ui::EditorId = celestina_ui::EditorId(1);

/// 200 lines of Rust-like text for the editor board, a few of them long
/// enough to wrap.
fn editor_sample() -> String {
    (1..=200)
        .map(|n| match n % 10 {
            0 => format!("// Line {n}: a comment long enough to wrap at the board's width, so the gutter shows one number for two rows."),
            5 => String::new(),
            _ => format!("    let value_{n} = compute({n}) + \"text\".len();"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The segment chosen as the gallery opens.
const SIZE_AT_START: usize = 1;

/// The width the gallery gives a control that takes the width it is given
/// (a slider, a field), so its boards line up. No token names it.
const BOARD_WIDTH: f32 = 260.0;

/// The width of a thumbnail tile: the preview's grid never goes under 132 px;
/// the gallery's boards use a wider one so the picture reads. No token names
/// it.
const TILE_WIDTH: f32 = 160.0;

/// The sides, in pixels, of the picture the thumbnail section shows: the
/// tile's own aspect, as an app that decodes with `decode_cover_file` gets.
const PICTURE: (u32, u32) = (320, 180);

/// The rows of the virtual list's board, their height and the height of the
/// board's viewport. No token names them.
const LIST_ROWS: usize = 10_000;
const LIST_ROW: f32 = 30.0;
const LIST_VIEWPORT: f32 = 210.0;

/// The usage board's folder: name and bytes, biggest first, with a tail of
/// small entries that merge into the remainder tile. No token names it.
const USAGE_ENTRIES: [(&str, u64); 12] = [
    ("Videos", 96 << 30),
    ("Games", 71 << 30),
    ("Pictures", 33 << 30),
    ("Projects", 21 << 30),
    ("Music", 14 << 30),
    ("Downloads", 9 << 30),
    ("Documents", 3 << 30),
    ("Backups", 1 << 30),
    (".cache", 600 << 20),
    ("notes.txt", 300 << 20),
    ("a.log", 1 << 20),
    ("b.log", 1 << 20),
];

/// The treemap's box and the usage list's panel. No token names them.
const USAGE_MAP: (f32, f32) = (460.0, 250.0);
const USAGE_LIST: (f32, f32) = (460.0, 240.0);

/// The options of the segmented control.
const SIZES: [&str; 3] = ["Small", "Normal", "Large"];

/// The icon segmented control: what a capture can take, each icon with the
/// label its popup shows.
fn icon_targets() -> [(&'static str, Label); 3] {
    [
        ("monitor", Label::new("Screen").key("1")),
        ("app-window", Label::new("Window").key("2")),
        ("crop", Label::new("Region").key("3")),
    ]
}

/// The options of the select's menu; the last one cannot be chosen.
const OUTPUTS: [&str; 4] = ["Automatic", "Speakers", "Headphones", "HDMI (unplugged)"];

/// The menu's last item, an action that destroys something.
const FORGET: &str = "Forget device";

/// The shortcut that opens the select's menu: Ctrl+M (`XKB_KEY_m`).
const MENU_SHORTCUT: u16 = 1;
const XKB_KEY_LOWER_M: u32 = 0x6d;

/// The shortcut that opens the dialog: Ctrl+D (`XKB_KEY_d`).
const DIALOG_SHORTCUT: u16 = 2;
const XKB_KEY_LOWER_D: u32 = 0x64;

/// The text field of the field section.
const NAME_FIELD: FieldId = FieldId(1);

/// The text field of the dialog.
const DIALOG_FIELD: FieldId = FieldId(3);
const DISABLED_FIELD: FieldId = FieldId(4);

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

/// The key of row `i` of the virtual list.
fn list_row_key(i: usize) -> Key {
    Key::indexed("gallery-list-row", i as u64)
}

/// The row of the virtual list that `key` names, if it names one.
fn list_row_of(key: Key) -> Option<usize> {
    (0..LIST_ROWS).find(|&i| list_row_key(i) == key)
}

/// The key of the usage board's tile or row `i`.
fn usage_item_key(i: usize) -> Key {
    Key::indexed("gallery-usage", i as u64)
}

fn usage_tile_of(key: Key) -> Option<usize> {
    (0..=USAGE_ENTRIES.len()).find(|&i| usage_item_key(i) == key)
}

fn usage_row_of(key: Key) -> Option<usize> {
    (0..USAGE_ENTRIES.len()).find(|&i| usage_row_key(i) == key)
}

fn usage_row_key(i: usize) -> Key {
    Key::indexed("gallery-usage-row", i as u64)
}

fn gib(bytes: u64) -> String {
    let gib = bytes as f64 / f64::from(1_u32 << 30);
    if gib >= 1.0 {
        format!("{gib:.1} GiB")
    } else {
        format!("{:.0} MiB", gib * 1024.0)
    }
}

/// The folder's tiles, as the product builds them: `squarify` over the sizes
/// in the unit square, the merged tail as the remainder.
fn usage_tiles() -> Vec<Tile> {
    let sizes: Vec<u64> = USAGE_ENTRIES.iter().map(|(_, bytes)| *bytes).collect();
    let unit = LayoutRect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
    squarify(&sizes, unit)
        .into_iter()
        .enumerate()
        .map(|(at, placed)| {
            let r = placed.rect;
            let rect = celestina_app::Rect {
                x: r.x as f32,
                y: r.y as f32,
                w: r.w as f32,
                h: r.h as f32,
            };
            match placed.index {
                Some(i) => Tile {
                    key: usage_item_key(at),
                    rect,
                    label: USAGE_ENTRIES[i].0.to_owned(),
                    size: gib(USAGE_ENTRIES[i].1),
                    tone: Tone::PALETTE[i % Tone::PALETTE.len()],
                    marked: i == 0,
                    dimmed: i == 5,
                    remainder: false,
                },
                None => Tile {
                    key: usage_item_key(at),
                    rect,
                    label: "Other".to_owned(),
                    size: String::new(),
                    tone: Tone::Neutral,
                    marked: false,
                    dimmed: false,
                    remainder: true,
                },
            }
        })
        .collect()
}

/// The folder's rows, biggest first as given.
fn usage_rows() -> Vec<UsageRow> {
    let total: u64 = USAGE_ENTRIES.iter().map(|(_, bytes)| *bytes).sum();
    USAGE_ENTRIES
        .iter()
        .enumerate()
        .map(|(i, (name, bytes))| {
            let share = *bytes as f32 / total as f32;
            UsageRow {
                key: usage_row_key(i),
                icon: Some(IconKey::Semantic(if i < 7 { "folder" } else { "file" })),
                name: (*name).to_owned(),
                detail: if i < 7 {
                    format!("{} items", 40 + i * 13)
                } else {
                    String::new()
                },
                size: gib(*bytes),
                share,
                tone: Tone::PALETTE[i % Tone::PALETTE.len()],
                marked: i == 0,
            }
        })
        .collect()
}

/// The dialog's field, its Cancel and its main button.
fn dialog_field_key() -> Key {
    Key::named("gallery-dialog/field")
}

fn dialog_cancel_key() -> Key {
    Key::named("gallery-dialog/cancel")
}

fn dialog_main_key() -> Key {
    Key::named("gallery-dialog/main")
}

/// What a worker asks of the gallery.
enum Ask {
    /// Give the focus to this control.
    Focus(Key),
    /// Turn every toggle, check and mute over.
    Flip,
    /// Open the select's menu (`--open-menu`, once the window is laid out).
    OpenMenu,
    /// Show a notice of this kind (`--open-notice`).
    Notice(NoticeKind),
    /// The graph takes its next sample (`--graph-glide`).
    Sample,
    /// Open the demo layer (`--layer-demo`).
    OpenLayer,
}

/// The demo layer's size and margin, logical px (`--layer-demo`).
const LAYER_DEMO_SIZE: (u32, u32) = (240, 135);
const LAYER_DEMO_MARGIN: i32 = 24;

/// The side of the demo drag's icon, px.
const DRAG_DEMO_ICON: u32 = 48;

/// The gallery's own executable as a `text/uri-list` line, its path
/// percent-encoded; `None` when it cannot be found.
fn own_file_uri() -> Option<String> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::env::current_exe().ok()?;
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri.push_str("\r\n");
    Some(uri)
}

fn layer_demo_key() -> Key {
    Key::named("gallery-layer")
}

/// The samples of the graph section: a seeded random walk in 0..1, the
/// newest last, and how many have come.
struct Graph {
    samples: VecDeque<f32>,
    seed: u32,
    /// The samples taken so far: what the glide travels to.
    count: u64,
}

impl Graph {
    /// A graph already full, so the first frame shows a curve.
    fn new() -> Graph {
        let mut graph = Graph {
            samples: VecDeque::new(),
            seed: GRAPH_SEED,
            count: 0,
        };
        for _ in 0..=GRAPH_SAMPLES {
            graph.next();
        }
        graph
    }

    /// Takes the next sample: the walk steps by up to 0.2 either way.
    fn next(&mut self) {
        // xorshift32: a fixed sequence, no clock.
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        let step = (x as f32 / u32::MAX as f32 - 0.5) * 0.4;
        let last = self.samples.back().copied().unwrap_or(0.4);
        if self.samples.len() > GRAPH_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back((last + step).clamp(0.02, 0.98));
        self.count += 1;
    }
}

/// The notice of `kind`: its icon and its text.
fn notice_of(kind: NoticeKind) -> Notice {
    match kind {
        NoticeKind::Info => Notice {
            icon: "info",
            text: "Airplane mode is on".to_owned(),
            kind,
        },
        NoticeKind::Error => Notice {
            icon: "circle-alert",
            text:
                "Could not connect to \"Guest 5G\": wrong password or the network is out of reach"
                    .to_owned(),
            kind,
        },
    }
}

struct Gallery {
    /// The editor board got its sample text.
    editor_filled: bool,
    scroll: ScrollState,
    /// The cursor and the scroll of the virtual list's board.
    list: ListState,
    /// The cursor of the usage board's treemap, and the cursor and scroll of
    /// its list.
    map_cursor: Option<usize>,
    usage: ListState,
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
    /// The icon segment chosen (an index of `icon_targets`).
    target: usize,
    /// The output the select shows, an index of `OUTPUTS`.
    output: usize,
    password: SecretInput,
    /// The dialog is shown.
    dialog: bool,
    /// The live thumbnail tile is the chosen one.
    chosen: bool,
    /// The picture of the thumbnail section, once uploaded: `None` until the
    /// first frame, `Some(None)` if the upload failed.
    picture: Option<Option<ImageHandle>>,
    /// `--open-menu` waits for the first layout to show the select.
    open_menu: bool,
    graph: Graph,
    /// The graph glides by a step after each sample (`--graph-glide on`).
    graph_glide: bool,
    /// Only the graph section is shown (`--graph-glide` given).
    graph_only: bool,
    /// Where the gallery asks itself for what only a handler can do, once
    /// `run` has started the loop.
    wake: Rc<OnceCell<Sender<Ask>>>,
    /// The demo layer, while it is open (`--layer-demo`).
    layer: Option<LayerId>,
    /// `--drop-demo`: the window takes drops.
    drop_demo: bool,
}

/// A test picture of `w` by `h` pixels, straight RGBA: a warm gradient with
/// a lighter frame inset by a tenth of the short side and a dark disc in the
/// middle, so a crop or a stretch shows.
fn picture(w: u32, h: u32) -> Vec<u8> {
    let inset = w.min(h) / 10;
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let radius = w.min(h) as f32 / 4.0;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let t = (x + y) as f32 / (w + h) as f32;
            let mut px = [
                (200.0 - 90.0 * t) as u8,
                (120.0 + 40.0 * t) as u8,
                (70.0 + 130.0 * t) as u8,
            ];
            let on_frame = (x >= inset && x < w - inset && y >= inset && y < h - inset)
                && !(x >= inset + 3 && x < w - inset - 3 && y >= inset + 3 && y < h - inset - 3);
            if on_frame {
                px = [240, 235, 225];
            }
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            if dx * dx + dy * dy < radius * radius {
                px = [30, 32, 40];
            }
            rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
    }
    rgba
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
    /// The graph: the last minute's samples as a monotone curve with its
    /// area under it, 100 % at the top. With the glide on, the curve is one
    /// step to the right of its place when a sample comes and travels to it
    /// in `--m-normal` on the standard curve; reduced motion makes it a jump.
    fn graph_view(&self, name: &str, cx: &ViewCx<'_>) -> View {
        let (w, h) = GRAPH_SIZE;
        let step = w / (GRAPH_SAMPLES - 1) as f32;
        let lag = if self.graph_glide {
            let normal = Duration::from_millis(u64::from(cx.theme.motion.normal));
            let travelled = cx.glide(
                control_key(name, 0),
                0,
                self.graph.count as f32,
                Glide::standard(normal),
            );
            (self.graph.count as f32 - travelled).clamp(0.0, 1.0)
        } else {
            0.0
        };
        // One sample more than shown: the oldest leaves by the left edge and
        // the newest enters by the right as the curve glides; the box's clip
        // hides both the rest of the time.
        let points: Vec<(f32, f32)> = self
            .graph
            .samples
            .iter()
            .enumerate()
            .map(|(i, v)| ((i as f32 - 1.0 + lag) * step, h * (1.0 - v)))
            .collect();
        let curve = monotone(&points);
        let mut area = curve.clone();
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            area.line_to(last.0, h);
            area.line_to(first.0, h);
            area.close();
        }
        let ink = Ink::of(Role::GlyphAccentBlue);
        let parts = vec![
            DrawPart {
                shape: DrawShape::Area { path: area },
                ink: ink.alpha(GRAPH_FILL_ALPHA),
            },
            DrawPart {
                shape: DrawShape::Line {
                    path: curve,
                    width: GRAPH_STROKE,
                },
                ink,
            },
        ];
        // The clip is the box's: a drawing is not cut at its edge.
        view::col(board_key(name, 0))
            .size(w, h)
            .radius(cx.theme.radius_md)
            .clip()
            .child(view::draw(control_key(name, 0), parts).size(w, h))
    }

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
                icon_button(key, "settings", Label::new("Settings"), enabled, cx)
            })],
            "icon-label" => {
                // Hover or Tab onto a control to see its label.
                let cell = |n: u64, text: &str, control: View| shown(name, n, text, control, cx);
                let key = |n: u64| control_key(name, n);
                vec![line(
                    board_key(name, 0),
                    vec![
                        cell(
                            0,
                            "name",
                            icon_button(key(0), "settings", Label::new("Open settings"), true, cx),
                        ),
                        cell(
                            1,
                            "off, with reason",
                            icon_button(
                                key(1),
                                "settings",
                                Label::new("Open settings").off_because("pick one in the list"),
                                false,
                                cx,
                            ),
                        ),
                        cell(
                            2,
                            "with key",
                            icon_button(
                                key(2),
                                "settings",
                                Label::new("Open settings").key("Ctrl+,"),
                                true,
                                cx,
                            ),
                        ),
                        cell(
                            3,
                            "switch on",
                            icon_switch(
                                key(3),
                                "settings",
                                Label::new("Turn it off"),
                                true,
                                true,
                                cx,
                            ),
                        ),
                        cell(
                            4,
                            "switch off",
                            icon_switch(
                                key(4),
                                "settings",
                                Label::new("Turn it on"),
                                false,
                                true,
                                cx,
                            ),
                        ),
                    ],
                )]
            }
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
                            icon_toggle(key(n), glyph(), Label::new("Toggle"), on, enabled, cx),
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
                                text_field(key(0), NAME_FIELD, "Device name", None, true, cx),
                            ),
                            wide(
                                1,
                                "error",
                                text_field(
                                    key(1),
                                    FieldId(2),
                                    "Device name",
                                    Some("A name cannot be empty"),
                                    true,
                                    cx,
                                ),
                            ),
                            wide(
                                3,
                                "disabled",
                                text_field(key(3), DISABLED_FIELD, "Device name", None, false, cx),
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
                select(key, OUTPUTS[self.output], enabled, cx)
            })],
            "segmented" => {
                // The icon segments: the live one, one with a segment under
                // the pointer and one with the last segment chosen.
                let targets = icon_targets();
                cx.pose(segment_key(&control_key(name, 2), 1), Pose::Hovered);
                vec![
                    line(
                        board_key(name, 0),
                        vec![shown(
                            name,
                            0,
                            "live",
                            segmented(control_key(name, 0), &SIZES, self.size, cx),
                            cx,
                        )],
                    ),
                    line(
                        board_key(name, 1),
                        vec![
                            shown(
                                name,
                                1,
                                "icons, live",
                                segmented_icons(control_key(name, 1), &targets, self.target, cx),
                                cx,
                            ),
                            shown(
                                name,
                                2,
                                "icons, hover",
                                segmented_icons(control_key(name, 2), &targets, 0, cx),
                                cx,
                            ),
                            shown(
                                name,
                                3,
                                "icons, last chosen",
                                segmented_icons(control_key(name, 3), &targets, 2, cx),
                                cx,
                            ),
                        ],
                    ),
                ]
            }
            "section-label" => vec![
                section_label(control_key(name, 0), "Networks", cx),
                section_label(control_key(name, 1), "Networks", cx),
            ],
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
            "graph" => vec![self.graph_view(name, cx)],
            "thumbnail" => vec![self.thumbnails(name, cx)],
            "list" => vec![self.virtual_list(name, cx)],
            "usage" => self.usage_boards(name, cx),
            "editor" => vec![view::col(board_key(name, 0))
                .size(EDITOR_BOARD.0, EDITOR_BOARD.1)
                .child(text_editor(
                    control_key(name, 0),
                    GALLERY_EDITOR,
                    14.0,
                    true,
                ))],
            "dialog" => vec![button(
                control_key(name, 0),
                "Open dialog",
                ButtonKind::Normal,
                true,
                cx,
            )],
            "notice" => vec![line(
                board_key(name, 0),
                vec![
                    button(
                        control_key(name, 0),
                        "Show info",
                        ButtonKind::Normal,
                        true,
                        cx,
                    ),
                    button(
                        control_key(name, 1),
                        "Show error",
                        ButtonKind::Normal,
                        true,
                        cx,
                    ),
                ],
            )],
            _ => Vec::new(),
        }
    }

    /// The board of the thumbnail control: the pulse, the unreadable mark, a
    /// live ready tile (a click chooses it) and the same posed under the
    /// pointer and held down, and the chosen ones.
    fn thumbnails(&self, name: &str, cx: &ViewCx<'_>) -> View {
        let size = (TILE_WIDTH, thumbnail_height(TILE_WIDTH));
        let ready = self
            .picture
            .flatten()
            .map_or(ThumbState::Failed, ThumbState::Ready);
        let key = |n: u64| control_key(name, n);
        cx.pose(key(2), Pose::Hovered);
        cx.pose(key(3), Pose::Pressed);
        let tile = |n: u64, image: ThumbState, chosen: bool, text: &str| {
            shown(
                name,
                n,
                text,
                thumbnail(key(n), image, chosen, size, cx),
                cx,
            )
        };
        let mut board = line(
            board_key(name, 0),
            vec![
                tile(0, ready, self.chosen, "live: click to choose"),
                tile(1, ThumbState::Loading, false, "loading"),
                tile(2, ready, false, "hover"),
                tile(3, ready, false, "pressed"),
            ],
        );
        board.style.flex_wrap = taffy::FlexWrap::Wrap;
        let second = line(
            board_key(name, 1),
            vec![
                tile(4, ready, true, "chosen"),
                tile(5, ThumbState::Failed, false, "unreadable"),
                tile(6, ThumbState::Loading, true, "chosen, loading"),
            ],
        );
        view::col(board_key(name, 2))
            .gap(spacing::LG)
            .child(board)
            .child(second)
    }

    /// The menu of the live select: the outputs, the one shown current and
    /// the last disabled, then the destructive action.
    fn menu(&self) -> Vec<MenuItem> {
        let last = OUTPUTS.len() - 1;
        OUTPUTS
            .iter()
            .enumerate()
            .map(|(index, label)| MenuItem {
                label: (*label).to_owned(),
                kind: MenuItemKind::Choice {
                    current: index == self.output,
                },
                enabled: index != last,
            })
            .chain([MenuItem {
                label: FORGET.to_owned(),
                kind: MenuItemKind::Destructive,
                enabled: true,
            }])
            .collect()
    }

    /// The board of the virtual list: 10,000 rows, of which a frame builds
    /// the few in view. Tab focuses it; Up, Down, Home, End, Page Up and
    /// Page Down move the cursor.
    fn virtual_list(&self, name: &str, cx: &ViewCx<'_>) -> View {
        let rows = Rows::Uniform {
            count: LIST_ROWS,
            height: LIST_ROW,
        };
        let text = TextStyle {
            size: cx.theme.type_scale.row_title,
            weight: Weight::Regular,
            tabular: true,
            role: Role::TextHi,
        };
        let cursor = self.list.cursor();
        let body = list(control_key(name, 0), &self.list, rows, LIST_VIEWPORT, |i| {
            let mut row = view::row(list_row_key(i))
                .height(LIST_ROW)
                .padding_xy(spacing::MD, 0.0)
                .interactive()
                .child(view::text(
                    Key::indexed("gallery-list-text", i as u64),
                    &format!("Row {}", i + 1),
                    text,
                ));
            row.style.align_items = AlignItems::CENTER;
            if cursor == Some(i) {
                row = row.fill(Role::HairlineControl).radius(spacing::SM);
            }
            row
        });
        let built = format!("{LIST_ROWS} rows; a frame builds only the ones in view");
        let mut board = view::col(board_key(name, 0))
            .gap(spacing::XS)
            .child(body.width(BOARD_WIDTH))
            .child(caption(board_key("list/caption", 0), &built, cx));
        board.style.align_items = AlignItems::START;
        board
    }

    /// The usage board: the folder laid out by `squarify` in a treemap, and
    /// the same entries in the usage list. The first entry is marked and
    /// the sixth dimmed, to show both states.
    fn usage_boards(&self, name: &str, cx: &ViewCx<'_>) -> Vec<View> {
        let tiles = usage_tiles();
        let map = treemap(control_key(name, 0), &tiles, self.map_cursor, USAGE_MAP, cx);
        let rows = usage_rows();
        let list = usage_list(
            control_key(name, 1),
            &self.usage,
            &rows,
            USAGE_LIST,
            "Empty folder",
            cx,
        );
        vec![
            map,
            list,
            caption(
                board_key("usage/caption", 0),
                "Tab focuses a map's cursor tile or the list; arrows move the cursor",
                cx,
            ),
        ]
    }

    /// A key for the usage board: the arrows walk the tiles in their order,
    /// the focus following the cursor; the list takes the list keys.
    fn usage_key(
        &mut self,
        key: Key,
        list_key: ListKey,
        mods: KeyMods,
        cx: &mut AppCx<'_>,
    ) -> bool {
        let tiles = usage_tiles();
        if let Some(at) = tiles.iter().position(|t| t.key == key) {
            let walk = |from: usize, forward: bool| {
                let mut i = from;
                loop {
                    i = if forward { i + 1 } else { i.checked_sub(1)? };
                    match tiles.get(i) {
                        Some(t) if !t.remainder => return Some(i),
                        Some(_) => {}
                        None => return None,
                    }
                }
            };
            let to = match list_key {
                ListKey::Left | ListKey::Up => walk(at, false),
                ListKey::Right | ListKey::Down => walk(at, true),
                _ => return false,
            }
            .unwrap_or(at);
            self.map_cursor = Some(to);
            cx.focus(tiles[to].key);
            return true;
        }
        let rows = Rows::Uniform {
            count: USAGE_ENTRIES.len(),
            height: spacing::ROW_HEIGHT,
        };
        self.usage
            .key(list_key, mods, rows, USAGE_LIST.1 - 2.0 * spacing::SM)
            == ListOutcome::Moved
    }

    /// A list key for the virtual list.
    fn list_key(&mut self, key: ListKey, mods: KeyMods) -> bool {
        let rows = Rows::Uniform {
            count: LIST_ROWS,
            height: LIST_ROW,
        };
        self.list.key(key, mods, rows, LIST_VIEWPORT) == ListOutcome::Moved
    }

    /// Shows or hides the dialog, saying why on standard error.
    fn show_dialog(&mut self, shown: bool, why: &str, cx: &mut AppCx<'_>) {
        if self.dialog != shown {
            self.dialog = shown;
            let what = if shown { "opened" } else { "closed" };
            eprintln!("gallery: the dialog {what} ({why})");
            cx.redraw();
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
        } else if key == live("thumbnail") {
            self.chosen = !self.chosen;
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
        } else if let Some(index) =
            (0..icon_targets().len()).find(|&i| key == segment_key(&control_key("segmented", 1), i))
        {
            self.target = index;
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
        // With the graph fed (`--graph-glide`) the window shows the graph alone:
        // the spinner section asks for a frame every vsync, which would bury
        // the graph's own cost.
        let shown = SECTIONS
            .iter()
            .enumerate()
            .filter(|(_, (name, _))| !self.graph_only || *name == "graph");
        let sections = shown.map(|(index, (name, text))| {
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

    fn accepts_drop(&self, key: Key) -> bool {
        self.drop_demo && key == Key::named("gallery-root")
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        if self.picture.is_none() {
            let (w, h) = PICTURE;
            self.picture = Some(cx.upload(&picture(w, h), PICTURE));
        }
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if ev == UiEvent::DragStart(layer_demo_key()) {
            if let Some(uri) = own_file_uri() {
                let side = DRAG_DEMO_ICON;
                let icon = [0x80, 0x80, 0x80, 0xff].repeat((side * side) as usize);
                let started = cx.start_drag_with_icon(
                    layer_demo_key(),
                    "text/uri-list",
                    uri.into_bytes(),
                    icon,
                    (side, side),
                );
                eprintln!("gallery: drag started: {started}");
            }
            return;
        }
        if let UiEvent::DropHover { key } = ev {
            eprintln!("gallery: drop hover: {}", key.is_some());
            return;
        }
        if let UiEvent::Dropped { bytes, .. } = ev {
            for line in bytes.split(|b| *b == b'\n') {
                let line = line.strip_suffix(b"\r").unwrap_or(line);
                if !line.is_empty() {
                    eprintln!("gallery: dropped {}", line.escape_ascii());
                }
            }
            return;
        }
        if let UiEvent::DragEnded { dropped, .. } = ev {
            eprintln!("gallery: drag ended, dropped: {dropped}");
            return;
        }
        if ev == UiEvent::Click(layer_demo_key()) {
            if let Some(layer) = self.layer.take() {
                cx.close_layer(layer);
                eprintln!("gallery: the layer closed");
            }
            return;
        }
        let changed = match ev {
            UiEvent::Scroll(key, _, dy) if list_row_of(key).is_some() => {
                // Over the virtual list the wheel is the list's.
                self.list.scroll_mut().wheel(dy)
            }
            UiEvent::Scroll(key, _, dy)
                if usage_row_of(key).is_some() || key == control_key("usage", 1) =>
            {
                self.usage.scroll_mut().wheel(dy)
            }
            UiEvent::Scroll(_, _, dy) => self.scroll.wheel(dy),
            UiEvent::Key(key, list_key, mods) if key == control_key("list", 0) => {
                self.list_key(list_key, mods)
            }
            UiEvent::Key(key, list_key, mods)
                if key == control_key("usage", 1) || usage_tile_of(key).is_some() =>
            {
                self.usage_key(key, list_key, mods, cx)
            }
            UiEvent::Click(key) if usage_tile_of(key).is_some() => {
                self.map_cursor = usage_tile_of(key);
                cx.focus(key);
                true
            }
            UiEvent::Click(key) if usage_row_of(key).is_some() => {
                self.usage.set_cursor(usage_row_of(key));
                cx.focus(control_key("usage", 1));
                true
            }
            UiEvent::Click(key) if list_row_of(key).is_some() => {
                self.list.set_cursor(list_row_of(key));
                cx.focus(control_key("list", 0));
                true
            }
            UiEvent::Click(key) | UiEvent::Activate(key) if key == control_key("select", 0) => {
                cx.open_menu(key, self.menu());
                false
            }
            UiEvent::Click(key) | UiEvent::Activate(key) if key == control_key("dialog", 0) => {
                self.show_dialog(true, "button", cx);
                false
            }
            UiEvent::Click(key) | UiEvent::Activate(key) if key == control_key("notice", 0) => {
                cx.show_notice(notice_of(NoticeKind::Info));
                false
            }
            UiEvent::Click(key) | UiEvent::Activate(key) if key == control_key("notice", 1) => {
                cx.show_notice(notice_of(NoticeKind::Error));
                false
            }
            UiEvent::Click(key) | UiEvent::Activate(key) if key == dialog_cancel_key() => {
                self.show_dialog(false, "cancel", cx);
                false
            }
            UiEvent::Click(key) | UiEvent::Activate(key)
                if key == dialog_main_key() || key == dialog_field_key() =>
            {
                self.show_dialog(false, "main", cx);
                false
            }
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
            Ask::OpenMenu => cx.open_menu(control_key("select", 0), self.menu()),
            Ask::Notice(kind) => cx.show_notice(notice_of(kind)),
            Ask::Sample => self.graph.next(),
            Ask::OpenLayer => {
                self.layer = Some(cx.open_layer(LayerSpec {
                    output: LayerOutput::Focused,
                    anchors: Anchoring::BottomRight,
                    margins: Margin {
                        right: LAYER_DEMO_MARGIN,
                        bottom: LAYER_DEMO_MARGIN,
                        ..Margin::default()
                    },
                    size: LAYER_DEMO_SIZE,
                    blur: true,
                }));
                eprintln!("gallery: the layer opened");
            }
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

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if id == MENU_SHORTCUT {
            eprintln!("gallery: the shortcut opened the menu");
            cx.open_menu(control_key("select", 0), self.menu());
        } else if id == DIALOG_SHORTCUT {
            self.show_dialog(true, "shortcut", cx);
        }
    }

    fn layer_view(&self, _id: LayerId, cx: &ViewCx<'_>) -> Option<View> {
        let caption = TextStyle {
            size: cx.theme.type_scale.body,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        };
        let mut plate = view::col(layer_demo_key())
            .size(cx.size.0, cx.size.1)
            .interactive()
            .child(view::text(
                Key::named("gallery-layer/caption"),
                "A layer: click to close, drag to share",
                caption,
            ));
        plate.style.align_items = AlignItems::CENTER;
        plate.style.justify_content = JustifyContent::CENTER;
        Some(plate)
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        if !self.dialog {
            return None;
        }
        let title = TextStyle {
            size: cx.theme.type_scale.title,
            weight: Weight::Semibold,
            tabular: false,
            role: Role::TextHi,
        };
        let mut buttons = view::row(Key::named("gallery-dialog/buttons"))
            .gap(spacing::SM)
            .child(button(
                dialog_cancel_key(),
                "Cancel",
                ButtonKind::Cancel,
                true,
                cx,
            ))
            .child(button(
                dialog_main_key(),
                "Rename",
                ButtonKind::Main,
                true,
                cx,
            ));
        buttons.style.justify_content = JustifyContent::END;
        Some(
            view::col(Key::named("gallery-dialog"))
                .gap(spacing::LG)
                .child(view::text(
                    Key::named("gallery-dialog/title"),
                    "Rename device",
                    title,
                ))
                .child(text_field(
                    dialog_field_key(),
                    DIALOG_FIELD,
                    "Device name",
                    None,
                    true,
                    cx,
                ))
                .child(buttons),
        )
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        self.show_dialog(false, "escape", cx);
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        eprintln!("gallery: menu item {index} chosen");
        if index < OUTPUTS.len() {
            self.output = index;
            cx.redraw();
        }
    }

    fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        (key == self.password.key()).then_some(&mut self.password)
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        if !self.editor_filled {
            if let Some(editor) = cx.editor_mut(GALLERY_EDITOR) {
                editor.set_text(&editor_sample());
                self.editor_filled = true;
            }
        }
        self.scroll.follow(scroll_key(), cx);
        self.list.scroll_mut().follow(control_key("list", 0), cx);
        self.usage.scroll_mut().follow(control_key("usage", 1), cx);
        // A menu opens on an anchor the window shows: ask for it once the
        // select has been laid out.
        if self.open_menu && cx.rect_of(control_key("select", 0)).is_some() {
            if let Some(sender) = self.wake.get() {
                self.open_menu = false;
                // A loop that is gone has no menu to open.
                let _ = sender.send(Ask::OpenMenu);
            }
        }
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
    open_menu: bool,
    open_dialog: bool,
    open_notice: Option<NoticeKind>,
    metrics: bool,
    /// `--graph-glide`: feed the graph, gliding or not.
    graph_glide: Option<bool>,
    /// `--layer-demo`: open the demo layer.
    layer_demo: bool,
    /// `--drop-demo`: the window takes drops.
    drop_demo: bool,
}

fn usage() -> String {
    let names: Vec<&str> = SECTIONS.iter().map(|(name, _)| *name).collect();
    format!(
        "usage: gallery [--exit-after SECONDS] [--page NAME] [--focus NAME] [--flip MILLISECONDS]\n               [--open-menu] [--open-dialog] [--open-notice info|error] [--metrics]\n               [--graph-glide on|off] [--layer-demo] [--drop-demo]\n  NAME is one of: {}",
        names.join(", ")
    )
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args {
        exit_after: None,
        page: None,
        focus: None,
        flip: None,
        open_menu: false,
        open_dialog: false,
        open_notice: None,
        metrics: false,
        graph_glide: None,
        layer_demo: false,
        drop_demo: false,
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
            "--open-menu" => parsed.open_menu = true,
            "--layer-demo" => parsed.layer_demo = true,
            "--drop-demo" => parsed.drop_demo = true,
            "--open-dialog" => parsed.open_dialog = true,
            "--open-notice" => {
                parsed.open_notice = Some(match args.next().as_deref() {
                    Some("info") => NoticeKind::Info,
                    Some("error") => NoticeKind::Error,
                    Some(other) => {
                        return Err(format!("--open-notice '{other}' is not info or error"))
                    }
                    None => return Err("--open-notice wants info or error".to_owned()),
                });
            }
            "--metrics" => parsed.metrics = true,
            "--graph-glide" => {
                parsed.graph_glide = Some(match args.next().as_deref() {
                    Some("on") => true,
                    Some("off") => false,
                    Some(other) => return Err(format!("--graph-glide '{other}' is not on or off")),
                    None => return Err("--graph-glide wants on or off".to_owned()),
                });
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    // The graph alone is shown: what waits for another section never comes.
    if parsed.graph_glide.is_some()
        && (parsed.page.is_some()
            || parsed.focus.is_some()
            || parsed.open_menu
            || parsed.open_dialog)
    {
        return Err("--graph-glide shows the graph alone: no --page, --focus, --open-menu or --open-dialog with it".to_owned());
    }
    Ok(parsed)
}

/// Runs the gallery with the process's arguments: the body of
/// `celestina-app`'s `gallery` example.
pub fn main() -> ExitCode {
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
        max_size: None,
        shortcuts: vec![
            Shortcut {
                id: MENU_SHORTCUT,
                keysym: XKB_KEY_LOWER_M,
                ctrl: true,
                shift: false,
                alt: false,
            },
            Shortcut {
                id: DIALOG_SHORTCUT,
                keysym: XKB_KEY_LOWER_D,
                ctrl: true,
                shift: false,
                alt: false,
            },
        ],
        exit_after: args.exit_after,
        metrics: args.metrics,
        icon_themes: celestina_paint::IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: args.drop_demo.then_some(celestina_app::DROP_URI_LIST),
    };
    let wake = Rc::new(OnceCell::new());
    let gallery = Gallery {
        scroll: ScrollState::new(),
        list: ListState::new(),
        map_cursor: None,
        editor_filled: false,
        usage: ListState::new(),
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
        target: 0,
        output: 0,
        password: SecretInput::new(control_key("field", 2)),
        dialog: args.open_dialog,
        chosen: false,
        picture: None,
        open_menu: args.open_menu,
        graph: Graph::new(),
        graph_glide: args.graph_glide == Some(true),
        graph_only: args.graph_glide.is_some(),
        wake: Rc::clone(&wake),
        layer: None,
        drop_demo: args.drop_demo,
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
    let open_notice = args.open_notice;
    let feed_graph = args.graph_glide.is_some();
    let layer_demo = args.layer_demo;
    let outcome = run(gallery, options, move |sender| {
        // Set once, here: it cannot be set already.
        let _ = wake.set(sender.clone());
        if let Some(key) = focus {
            // A loop that is gone has nobody to focus.
            let _ = sender.send(Ask::Focus(key));
        }
        if let Some(kind) = open_notice {
            // A loop that is gone has nobody to show it to.
            let _ = sender.send(Ask::Notice(kind));
        }
        if layer_demo {
            // A loop that is gone has no layer to open.
            let _ = sender.send(Ask::OpenLayer);
        }
        if feed_graph {
            let sender = sender.clone();
            // One sample a second; the thread ends with the loop.
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(1));
                if sender.send(Ask::Sample).is_err() {
                    break;
                }
            });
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
        Ok(metrics) => {
            if let Some(summary) = metrics {
                println!("{summary}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("gallery: {error}");
            ExitCode::FAILURE
        }
    }
}
