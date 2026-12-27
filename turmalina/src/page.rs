//! A device's page: the head plate (tile, state line, meta line, battery,
//! hosts) and one plate per capability group the device has, in a fixed
//! order. A group the device lacks draws nothing.

use celestina_app::{
    controls::{button, button_with_icon, card, segmented, ButtonKind},
    page, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key, View};
use turmalina_core::{Capability, Cell, Connection, Device, Kind, Note};

use crate::{
    copy,
    look::{self, BATTERY_BAR_HEIGHT, BATTERY_BAR_WIDTH, TILE, TILE_GLYPH, TILE_RADIUS},
    pages::{buttons, earbuds, gamepad, generic, keyboard, offline, pointer},
    profiles::{Profiles, Scope},
    side,
};

/// The two tabs of a mouse's page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Buttons,
    Pointer,
}

/// What the page shows beyond the device: the tab, and the profile being
/// edited with every profile the device has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub tab: Tab,
    pub scope: Scope,
    pub profiles: Profiles,
    /// The key of the top row whose row is shown.
    pub top_key: usize,
}

impl Shown {
    /// The overlay being edited, when the scope is an application's and it
    /// has one.
    pub fn overlay(&self) -> Option<&turmalina_core::Profile> {
        self.scope.overlay(&self.profiles)
    }
}

/// Whether `device`'s page has the two mouse tabs and the profile selector.
pub fn has_tabs(device: &Device) -> bool {
    device.connected
        && device.note != Some(Note::NoDriver)
        && groups(device)
            .iter()
            .any(|group| matches!(group, Group::Buttons | Group::Pointer))
}

/// The key of the tabs' segmented control.
pub fn tabs_key() -> Key {
    Key::named("turmalina-tabs")
}

/// The key of the profile selector.
pub fn scope_key() -> Key {
    Key::named("turmalina-scope")
}

/// The key of the head's hosts segments.
pub fn hosts_key() -> Key {
    Key::named("turmalina-head-hosts")
}

/// The key of board 8B's plate.
pub fn solaar_key() -> Key {
    Key::named("turmalina-solaar")
}

/// The key of "Volver a comprobar".
pub fn recheck_key() -> Key {
    Key::named("turmalina-recheck")
}

/// The capability groups, one plate each, in the order the page shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Buttons,
    Pointer,
    Wheel,
    ThumbWheel,
    Backlight,
    TopRow,
    Hosts,
    Noise,
    Sound,
    EarGestures,
    Other,
    Games,
    Light,
    Triggers,
    Vibration,
}

impl Group {
    /// Every group in the page's order.
    pub const ALL: [Group; 15] = [
        Group::Buttons,
        Group::Pointer,
        Group::Wheel,
        Group::ThumbWheel,
        Group::Backlight,
        Group::TopRow,
        Group::Hosts,
        Group::Noise,
        Group::Sound,
        Group::EarGestures,
        Group::Other,
        Group::Games,
        Group::Light,
        Group::Triggers,
        Group::Vibration,
    ];

    /// The plate's section label.
    pub const fn label(self) -> &'static str {
        match self {
            Group::Buttons => copy::GROUP_BUTTONS,
            Group::Pointer => copy::GROUP_POINTER,
            Group::Wheel => copy::GROUP_WHEEL,
            Group::ThumbWheel => copy::GROUP_THUMB_WHEEL,
            Group::Backlight => copy::GROUP_BACKLIGHT,
            Group::TopRow => copy::GROUP_TOP_ROW,
            Group::Hosts => copy::GROUP_HOSTS,
            Group::Noise => copy::GROUP_NOISE,
            Group::Sound => copy::GROUP_SOUND,
            Group::EarGestures => copy::GROUP_EAR_GESTURES,
            Group::Other => copy::GROUP_OTHER,
            Group::Games => copy::GROUP_GAMES,
            Group::Light => copy::GROUP_LIGHT,
            Group::Triggers => copy::GROUP_TRIGGERS,
            Group::Vibration => copy::GROUP_VIBRATION,
        }
    }

    /// An English name for node keys.
    pub const fn slug(self) -> &'static str {
        match self {
            Group::Buttons => "buttons",
            Group::Pointer => "pointer",
            Group::Wheel => "wheel",
            Group::ThumbWheel => "thumb-wheel",
            Group::Backlight => "backlight",
            Group::TopRow => "top-row",
            Group::Hosts => "hosts",
            Group::Noise => "noise",
            Group::Sound => "sound",
            Group::EarGestures => "ear-gestures",
            Group::Other => "other",
            Group::Games => "games",
            Group::Light => "light",
            Group::Triggers => "triggers",
            Group::Vibration => "vibration",
        }
    }

    /// Whether `capability` of a device of `kind` belongs to this group.
    /// The keyboard's controls are its top row; a mouse's are its buttons;
    /// hosts are a plate of their own only on a keyboard (the others show
    /// them in the head).
    fn holds(self, kind: Kind, capability: &Capability) -> bool {
        use Capability as C;
        match (self, capability) {
            (Group::Buttons, C::Controls { .. }) => kind != Kind::Keyboard,
            (Group::TopRow, C::Controls { .. }) => kind == Kind::Keyboard,
            (Group::TopRow, C::FnInversion { .. })
            | (Group::Pointer, C::PointerSpeed { .. })
            | (Group::Wheel, C::Wheel { .. })
            | (Group::ThumbWheel, C::ThumbWheel { .. })
            | (Group::Backlight, C::Backlight { .. })
            | (Group::Noise, C::NoiseControl { .. })
            | (Group::Sound, C::Equaliser { .. })
            | (Group::EarGestures, C::EarGestures(_))
            | (Group::Other, C::WearPause { .. } | C::Find { .. })
            | (Group::Games, C::XboxMode { .. })
            | (Group::Light, C::Light { .. } | C::PlayerNumber { .. } | C::MicLight { .. })
            | (Group::Triggers, C::TriggerResistance { .. })
            | (Group::Vibration, C::Vibration { .. }) => true,
            (Group::Hosts, C::Hosts { .. }) => kind == Kind::Keyboard,
            _ => false,
        }
    }
}

/// The key of `group`'s plate.
pub fn plate_key(group: Group) -> Key {
    Key::named(&format!("turmalina-plate-{}", group.slug()))
}

/// The key of the head plate.
pub fn head_key() -> Key {
    Key::named("turmalina-head")
}

/// The key of "Abrir Bluetooth en Cuprita".
pub fn cuprita_key() -> Key {
    Key::named("turmalina-open-cuprita")
}

/// The groups `device` has, in the page's order.
pub fn groups(device: &Device) -> Vec<Group> {
    Group::ALL
        .into_iter()
        .filter(|group| {
            device
                .capabilities
                .iter()
                .any(|capability| group.holds(device.kind, capability))
        })
        .collect()
}

/// The whole page of `device`: its head, then what its state shows.
pub fn build(device: &Device, cx: &ViewCx<'_>) -> View {
    build_with(device, &Shown::default(), cx)
}

/// [`build`] with the tab and profile `shown` says.
pub fn build_with(device: &Device, shown: &Shown, cx: &ViewCx<'_>) -> View {
    let solaar = device.connected && device.note == Some(Note::SolaarHoldsIt);
    let body = if !device.connected {
        offline::body(device, cx)
    } else if device.note == Some(Note::NoDriver) {
        generic::body(device, cx)
    } else {
        let tabs = has_tabs(device);
        let plates = plates_with(device, shown, cx, |group| match group {
            Group::Buttons => !tabs || shown.tab == Tab::Buttons,
            Group::Pointer | Group::Wheel | Group::ThumbWheel => !tabs || shown.tab == Tab::Pointer,
            _ => true,
        });
        if solaar {
            plates
                .into_iter()
                .map(|(plate, weight)| (look::dimmed(plate), weight))
                .collect()
        } else {
            plates
        }
    };
    let width = page::content_width(cx.theme, cx.size.0);
    // The note and the head are above the cards, full width.
    let mut above = Vec::new();
    if solaar {
        above.push(solaar_plate(cx));
    }
    above.push(head(device, cx));
    above.push(page::cards("turmalina", width, body));
    page::stack("turmalina-page", width, above)
}

/// Board 8B: another program holds the buttons.
fn solaar_plate(cx: &ViewCx<'_>) -> View {
    let end = button(recheck_key(), copy::RECHECK, ButtonKind::Normal, true, cx);
    let words = look::static_row(
        "turmalina-solaar",
        0,
        copy::SOLAAR_TITLE,
        copy::SOLAAR_DETAIL,
        Some(look::at_end(end)),
        cx,
    );
    let icon_row = look::middle(
        view::row(Key::named("turmalina-solaar-row"))
            .gap(cx.theme.spacing.md)
            .child(
                view::icon(
                    Key::named("turmalina-solaar-icon"),
                    "circle-alert",
                    icon::MD,
                )
                .tint(Role::Warning),
            )
            .child(words.grow()),
    );
    card(solaar_key(), vec![icon_row], cx)
}

/// The plates of the groups `device` has and `keep` takes.
pub fn plates(
    device: &Device,
    cx: &ViewCx<'_>,
    keep: impl Fn(Group) -> bool,
) -> Vec<(View, usize)> {
    plates_with(device, &Shown::default(), cx, keep)
}

/// [`plates`] with the tab and profile `shown` says.
pub fn plates_with(
    device: &Device,
    shown: &Shown,
    cx: &ViewCx<'_>,
    keep: impl Fn(Group) -> bool,
) -> Vec<(View, usize)> {
    groups(device)
        .into_iter()
        .filter(|group| keep(*group))
        .map(|group| (plate(group, device, shown, cx), weight(group)))
        .collect()
}

/// About how many rows `group`'s plate has: what the columns balance by.
fn weight(group: Group) -> usize {
    match group {
        Group::Buttons => 6,
        Group::TopRow | Group::EarGestures => 4,
        Group::Games => 1,
        _ => 3,
    }
}

/// `group`'s plate.
fn plate(group: Group, device: &Device, shown: &Shown, cx: &ViewCx<'_>) -> View {
    let key = plate_key(group);
    let node = match group {
        Group::Buttons => buttons::plate(device, shown, key, cx),
        Group::Pointer => pointer::pointer_plate(device, shown, key, cx),
        Group::Wheel => pointer::wheel_plate(device, shown, key, cx),
        Group::ThumbWheel => pointer::thumb_plate(device, shown, key, cx),
        Group::Backlight => keyboard::backlight_plate(device, key, cx),
        Group::TopRow => keyboard::top_row_plate(device, shown, key, cx),
        Group::Hosts => keyboard::hosts_plate(device, key, cx),
        Group::Noise => earbuds::noise_plate(device, key, cx),
        Group::Sound => earbuds::sound_plate(device, key, cx),
        Group::EarGestures => earbuds::gestures_plate(device, key, cx),
        Group::Other => earbuds::other_plate(device, key, cx),
        Group::Games => gamepad::games_plate(device, key, cx),
        Group::Light => gamepad::light_plate(device, key, cx),
        Group::Triggers => gamepad::triggers_plate(device, key, cx),
        Group::Vibration => gamepad::vibration_plate(device, key, cx),
    };
    if busy(group, device) {
        look::dimmed(node)
    } else {
        node
    }
}

/// Whether another program holds the pad, which dims the plates that write
/// to it.
fn busy(group: Group, device: &Device) -> bool {
    device.note == Some(Note::BusyElsewhere)
        && matches!(group, Group::Light | Group::Triggers | Group::Vibration)
}

/// How `device` is connected, for the head's second line.
pub fn via(device: &Device) -> String {
    match &device.connection {
        Connection::Receiver(name) => copy::via_receiver(name),
        Connection::Usb => copy::VIA_USB.to_owned(),
        Connection::Bluetooth => copy::VIA_BLUETOOTH.to_owned(),
    }
}

/// The battery cells of `device`.
fn cells(device: &Device) -> &[Cell] {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Battery { cells } => Some(cells.as_slice()),
            _ => None,
        })
        .unwrap_or_default()
}

fn hosts(device: &Device) -> Option<(usize, usize)> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Hosts { slots, current } => Some((usize::from(*current), slots.len())),
            _ => None,
        })
}

/// The head's lines for a connected device: the state line and the pieces of
/// the meta line, each with its role.
fn connected_lines(device: &Device) -> (String, Vec<(String, Role)>) {
    let cells = cells(device);
    let state = match cells {
        [one] => copy::battery_line(one.percent),
        [] => copy::STATE_CONNECTED.to_owned(),
        _ => copy::STATE_EARBUDS.to_owned(),
    };
    let mut meta = Vec::new();
    if side::battery_percent(device).is_some_and(side::is_low) {
        meta.push((copy::LOW_BATTERY.to_owned(), Role::Warning));
    }
    if device.note == Some(Note::BusyElsewhere) {
        meta.push((copy::BUSY_ELSEWHERE.to_owned(), Role::Warning));
    }
    meta.push((via(device), Role::TextLo));
    if device.kind == Kind::Earbuds {
        let detail = device
            .capabilities
            .iter()
            .find_map(|capability| match capability {
                Capability::Info { detail, .. } => detail.clone(),
                _ => None,
            });
        if let Some(detail) = detail {
            meta.push((copy::firmware(&detail), Role::TextLo));
        }
    } else if let Some((current, total)) = hosts(device) {
        meta.push((copy::host_of(current + 1, total), Role::TextLo));
    }
    (state, meta)
}

/// The head plate: tile, state and meta lines, and what stands at its end.
pub fn head(device: &Device, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let (state, meta, end) = if device.connected {
        let (state, meta) = connected_lines(device);
        (state, meta, battery_end(device, cx))
    } else {
        let (state, meta) = offline::lines(device);
        (state, meta, Vec::new())
    };
    let tile = look::centred(
        view::col(Key::named("turmalina-tile"))
            .size(TILE, TILE)
            .radius(TILE_RADIUS)
            .fill(Role::ControlFill)
            .child(
                view::icon(
                    Key::named("turmalina-tile-glyph"),
                    look::glyph(device),
                    TILE_GLYPH,
                )
                .tint(Role::TextHi),
            ),
    );
    let mut meta_row = view::row(Key::named("turmalina-head-meta"));
    for (index, (words, role)) in meta.iter().enumerate() {
        let words = if index == 0 {
            words.clone()
        } else {
            format!(" \u{b7} {words}")
        };
        meta_row = meta_row.child(look::text(
            Key::indexed("turmalina-head-meta-part", index as u64),
            &words,
            scale.row_secondary,
            Weight::Regular,
            *role,
        ));
    }
    meta_row = meta_row.wrap_items();
    let mut lines = view::col(Key::named("turmalina-head-lines"))
        .grow()
        .gap(cx.theme.spacing.xs)
        .child(
            look::text(
                Key::named("turmalina-head-state"),
                &state,
                scale.title,
                Weight::Regular,
                Role::TextHi,
            )
            .elide(),
        )
        .child(meta_row);
    lines.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let mut row = view::row(Key::named("turmalina-head-row"))
        .gap(cx.theme.spacing.lg)
        .child(tile)
        .child(lines)
        .children(end);
    row = look::middle(row);
    let bluetooth = device.connection == Connection::Bluetooth;
    if bluetooth && (!device.connected || device.note == Some(Note::NoDriver)) {
        row = row.child(cuprita_button(cx));
    }
    card(head_key(), vec![row.padding(cx.theme.spacing.sm)], cx)
}

/// "Abrir Bluetooth en Cuprita".
pub fn cuprita_button(cx: &ViewCx<'_>) -> View {
    button_with_icon(
        cuprita_key(),
        "settings",
        copy::OPEN_BLUETOOTH,
        ButtonKind::Normal,
        true,
        cx,
    )
}

/// The battery bar or the cells, then the hosts segment.
fn battery_end(device: &Device, cx: &ViewCx<'_>) -> Vec<View> {
    let scale = &cx.theme.type_scale;
    let mut end = Vec::new();
    match cells(device) {
        [] => {}
        [one] => end.push(battery_bar(one.percent, cx)),
        many => {
            let mut row = view::row(Key::named("turmalina-head-cells")).gap(cx.theme.spacing.xl);
            for (index, cell) in many.iter().enumerate() {
                let at = index as u64;
                row = row.child(
                    view::row(Key::indexed("turmalina-head-cell", at))
                        .gap(cx.theme.spacing.xs)
                        .child(look::text(
                            Key::indexed("turmalina-head-cell-name", at),
                            copy::cell_name(cell.name),
                            scale.body,
                            Weight::Regular,
                            Role::TextLo,
                        ))
                        .child(look::text(
                            Key::indexed("turmalina-head-cell-value", at),
                            &copy::percent(cell.percent),
                            scale.body,
                            Weight::Semibold,
                            Role::TextHi,
                        )),
                );
            }
            end.push(row);
        }
    }
    if let Some((current, total)) = hosts(device) {
        let labels: Vec<String> = (1..=total).map(|slot| slot.to_string()).collect();
        let options: Vec<&str> = labels.iter().map(String::as_str).collect();
        end.push(segmented(hosts_key(), &options, current, cx));
    }
    end
}

/// A bar with the percent after it; the warning role at or under
/// [`look::LOW_BATTERY`].
fn battery_bar(percent: u8, cx: &ViewCx<'_>) -> View {
    let role = if side::is_low(percent) {
        Role::Warning
    } else {
        Role::Accent
    };
    let filled = BATTERY_BAR_WIDTH * f32::from(percent.min(100)) / 100.0;
    let round = BATTERY_BAR_HEIGHT / 2.0;
    let track = view::col(Key::named("turmalina-battery-track"))
        .size(BATTERY_BAR_WIDTH, BATTERY_BAR_HEIGHT)
        .radius(round)
        .fill(Role::ControlFill)
        .clip()
        .child(
            view::col(Key::named("turmalina-battery-fill"))
                .size(filled, BATTERY_BAR_HEIGHT)
                .radius(round)
                .fill(role),
        );
    let value = look::text(
        Key::named("turmalina-battery-value"),
        &copy::percent(percent),
        cx.theme.type_scale.body,
        Weight::Regular,
        if side::is_low(percent) {
            Role::Warning
        } else {
            Role::TextHi
        },
    );
    look::middle(
        view::row(Key::named("turmalina-battery"))
            .gap(cx.theme.spacing.sm)
            .child(track)
            .child(value),
    )
}

/// The glyph's size the head's icons share, for the pages that borrow it.
pub const HEAD_ICON: f32 = icon::MD;
