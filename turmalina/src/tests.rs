//! The window's layout laid out for real with the toolkit's tree and a
//! fixed-advance measure, over the preview's devices: no window, no bus.

use std::time::Instant;

use celestina_app::{
    controls::testing::{laid_out, rect_of, texts},
    mode::Mode,
    ControlSurface, SurfaceLook, UiEvent, ViewCx,
};
use celestina_paint::{Role, Theme};
use celestina_tokens::generated::opacity;
use celestina_ui::{Key, Tree, View, ViewKind};
use turmalina_client::fake;
use turmalina_core::{
    Action, Capability, Connection, Control, ControlId, Device, DeviceId, Kind, Note, SetValue,
    XboxState,
};

use crate::{
    app::{window_options, Turmalina, Workers},
    copy,
    page::{self, Group},
    pages::{
        empty, generic,
        parts::{Node, Part},
    },
    side,
    source::{source_of, Link, Reading},
};

const WINDOW: (f32, f32) = (1200.0, 740.0);

/// `build`'s view through the real control surface.
fn surface_view<R>(size: (f32, f32), build: impl FnOnce(&ViewCx<'_>) -> R) -> R {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn named(name: &str) -> Device {
    fake::devices()
        .into_iter()
        .find(|device| device.name == name)
        .unwrap_or_else(|| {
            Device::new(
                DeviceId::usb(0, 0, None),
                name,
                Kind::Other,
                Connection::Usb,
            )
        })
}

fn app_with(devices: Vec<Device>) -> Turmalina {
    let mut app = Turmalina::new(Workers::new(source_of(Mode::Fake)));
    app.apply(Reading {
        seq: 1,
        devices: Ok(devices),
    });
    app
}

#[test]
fn side_list_orders_connected_first() {
    let mut devices = fake::devices();
    devices.reverse();
    let names: Vec<&str> = side::order(&devices)
        .into_iter()
        .map(|device| device.name.as_str())
        .collect();
    let connected = devices.iter().filter(|device| device.connected).count();
    assert!(side::order(&devices)[..connected]
        .iter()
        .all(|d| d.connected));
    assert!(side::order(&devices)[connected..]
        .iter()
        .all(|d| !d.connected));
    assert_eq!(names.len(), devices.len());

    let app = app_with(fake::devices());
    let view = surface_view(WINDOW, |cx| app.window(cx));
    let shown = texts_of(&view);
    let at = |words: &str| shown.iter().position(|text| text == words);
    let connected_label = at(copy::CONNECTED);
    let offline_label = at(copy::OFFLINE);
    assert!(connected_label < offline_label && connected_label.is_some());
    assert!(at("MX Master 3S") < offline_label);
    assert!(at("DualSense") > offline_label, "{shown:?}");
    assert!(at(copy::ADD_DEVICE) > at("DualSense"));
    // The first device is shown on selection.
    assert_eq!(app.selected(), Some(&fake::devices()[0].id));
}

#[test]
fn low_battery_is_warning() {
    let keyboard = named("MX Keys S");
    let mouse = named("MX Master 3S");
    let devices = vec![mouse.clone(), keyboard.clone()];
    let app = app_with(devices);
    let view = surface_view(WINDOW, |cx| app.window(cx));
    let role_of = |id: &DeviceId| match side::battery_key(app.devices(), id)
        .and_then(|key| find(&view, key))
        .map(|v| &v.kind)
    {
        Some(ViewKind::Text { style, .. }) => Some(style.role),
        _ => None,
    };
    assert_eq!(role_of(&keyboard.id), Some(Role::Warning));
    assert_ne!(role_of(&mouse.id), Some(Role::Warning));
    assert!(role_of(&mouse.id).is_some());
    assert!(side::is_low(20) && !side::is_low(21));
}

#[test]
fn a_missing_capability_draws_nothing() {
    let mouse = named("MX Master 3S");
    assert!(page::groups(&mouse).contains(&Group::Wheel));
    let mut without = mouse.clone();
    without
        .capabilities
        .retain(|capability| !matches!(capability, Capability::Wheel { .. }));
    assert!(!page::groups(&without).contains(&Group::Wheel));
    let pointer = page::Shown {
        tab: page::Tab::Pointer,
        ..page::Shown::default()
    };
    let view = surface_view(WINDOW, |cx| page::build_with(&without, &pointer, cx));
    assert!(find(&view, page::plate_key(Group::Wheel)).is_none());
    assert!(!texts_of(&view).iter().any(|text| text == copy::GROUP_WHEEL));
    // A neighbour the device has is still there.
    assert!(find(&view, page::plate_key(Group::ThumbWheel)).is_some());
    // A device with no capability but its battery has the head only.
    let mut bare = mouse;
    bare.capabilities
        .retain(|capability| matches!(capability, Capability::Battery { .. }));
    assert!(page::groups(&bare).is_empty());
    let view = surface_view(WINDOW, |cx| page::build(&bare, cx));
    assert!(Group::ALL
        .iter()
        .all(|group| find(&view, page::plate_key(*group)).is_none()));
}

#[test]
fn no_driver_page_has_three_facts() {
    let device = named("FIIO Snowsky Tiny B");
    assert_eq!(device.note, Some(Note::NoDriver));
    let view = surface_view(WINDOW, |cx| page::build(&device, cx));
    let shown = texts_of(&view);
    for fact in [
        copy::FACT_MAKER,
        "FIIO",
        copy::FACT_CONNECTION,
        copy::VIA_USB,
        copy::FACT_IDENTIFIER,
        "2972:0149",
        copy::NO_DRIVER_TITLE,
    ] {
        assert!(
            shown.iter().any(|text| text == fact),
            "missing {fact}: {shown:?}"
        );
    }
    assert!(find(&view, generic::plate_key()).is_some());
    // USB: nothing to open in Cuprita.
    assert!(find(&view, page::cuprita_key()).is_none());
    // A Bluetooth device with no driver offers Cuprita.
    let touch = named("2.4G + BT5.2 Touch");
    let view = surface_view(WINDOW, |cx| page::build(&touch, cx));
    assert!(find(&view, page::cuprita_key()).is_some());
}

#[test]
fn empty_state_has_two_buttons() {
    let app = app_with(Vec::new());
    assert_eq!(app.link(), &Link::Up(Vec::new()));
    let view = surface_view(WINDOW, |cx| app.window(cx));
    assert!(find(&view, empty::add_key()).is_some());
    assert!(find(&view, page::cuprita_key()).is_some());
    let shown = texts_of(&view);
    for words in [copy::EMPTY_TITLE, copy::EMPTY_DETAIL, copy::SECTION] {
        assert!(shown.iter().any(|text| text == words), "missing {words}");
    }
    let tree = laid_out(view, WINDOW);
    let add = rect_of(&tree, empty::add_key());
    let open = rect_of(&tree, page::cuprita_key());
    assert!(add.x + add.w <= open.x, "side by side, add first");
    assert!(add.y < WINDOW.1 && open.y < WINDOW.1);
}

#[test]
fn offline_page_is_dimmed() {
    let pad = named("DualSense");
    assert!(!pad.connected);
    let view = surface_view(WINDOW, |cx| page::build(&pad, cx));
    let plates = page::groups(&pad);
    assert!(!plates.is_empty());
    for group in plates {
        let plate = find(&view, page::plate_key(group));
        assert_eq!(plate.map(|plate| plate.opacity), Some(opacity::DISABLED));
    }
    assert!(texts_of(&view)
        .iter()
        .any(|text| text == copy::STATE_OFFLINE));
    assert!(find(&view, page::cuprita_key()).is_some());
    // The same device online dims nothing.
    let mut online = pad;
    online.connected = true;
    let view = surface_view(WINDOW, |cx| page::build(&online, cx));
    for group in page::groups(&online) {
        assert_eq!(
            find(&view, page::plate_key(group)).map(|p| p.opacity),
            Some(1.0)
        );
    }
}

#[test]
fn a_click_on_a_row_selects_its_device() -> Result<(), String> {
    let mut app = app_with(fake::devices());
    let keyboard = named("MX Keys S");
    assert!(app.on_event(&UiEvent::Click(
        side::row_key(app.devices(), &keyboard.id).ok_or("listed")?
    )));
    assert_eq!(app.selected(), Some(&keyboard.id));
    assert!(!app.on_event(&UiEvent::Click(
        side::row_key(app.devices(), &keyboard.id).ok_or("listed")?
    )));
    // A device that leaves hands the selection to the first one listed.
    assert!(app.apply_one(&keyboard.id, None));
    assert_eq!(app.selected(), Some(&fake::devices()[0].id));
    Ok(())
}

mod mouse {
    use celestina_app::{MenuItem, MenuItemKind};
    use celestina_tokens::generated::opacity;
    use taffy::LengthPercentage;
    use turmalina_core::{
        action::{Chord, NiriAction},
        profile::{Field, Profile, WheelSettings},
        Action, AppId, ControlId, KeyName, SetValue,
    };

    use super::*;
    use crate::{
        action_menu::{self, Pick, Target},
        app::{Message, Undo, Write},
        dialogs::{self, Captured, ChordDialog, CommandDialog},
        look,
        page::{Shown, Tab},
        pages::parts::{Gesture, Part, Slot},
        profiles::{self, Profiles, Scope},
    };

    fn row_key(part: Part) -> Key {
        Key::indexed("turmalina-row", part.code())
    }

    fn mouse() -> Device {
        named("MX Master 3S")
    }

    fn pointer_tab() -> Shown {
        Shown {
            tab: Tab::Pointer,
            ..Shown::default()
        }
    }

    fn blender() -> Result<Scope, turmalina_core::profile::AppIdError> {
        AppId::new("blender").map(Scope::App)
    }

    fn with_wheel(device: &mut Device, auto: bool) {
        for capability in &mut device.capabilities {
            if let Capability::Wheel { auto_free_spin, .. } = capability {
                *auto_free_spin = auto;
            }
        }
    }

    fn flat(items: &[MenuItem]) -> Vec<&MenuItem> {
        items
            .iter()
            .flat_map(|item| std::iter::once(item).chain(item.submenu.iter()))
            .collect()
    }

    #[test]
    fn gesture_control_has_five_nested_rows() -> Result<(), Box<dyn std::error::Error>> {
        let device = mouse();
        let control = ControlId(0xc3);
        assert!(matches!(
            super::super::pages::buttons::base_binding(&device, control),
            Action::Gestures(_)
        ));
        let view = surface_view(WINDOW, |cx| {
            page::build_with(&device, &Shown::default(), cx)
        });
        let inset = LengthPercentage::length(look::NESTED_INSET);
        for which in Gesture::ALL {
            let row = find(&view, row_key(Part::Binding(control, Slot::Gesture(which))));
            let row = row.ok_or("a nested row")?;
            assert_eq!(row.style.padding.left, inset);
        }
        let own = find(&view, row_key(Part::Binding(control, Slot::Whole))).ok_or("the row")?;
        assert_ne!(own.style.padding.left, inset);
        // A control that is not bound to gestures has none.
        let plain = find(
            &view,
            row_key(Part::Binding(ControlId(0x52), Slot::Gesture(Gesture::Up))),
        );
        assert!(plain.is_none());
        Ok(())
    }

    fn bind(device: &mut Device, control: ControlId, action: Action) {
        for capability in &mut device.capabilities {
            if let Capability::Controls { controls } = capability {
                for candidate in controls.iter_mut().filter(|c| c.id == control) {
                    candidate.binding = action.clone();
                }
            }
        }
    }

    #[test]
    fn a_button_of_its_own_takes_a_double_press() -> Result<(), Box<dyn std::error::Error>> {
        use crate::app::{Edit, Turmalina};
        use turmalina_core::PlainAction;
        let thumb = ControlId(0xc3);
        let held = Action::Keys(Chord::new(vec![KeyName::SuperLeft])?);
        let overview = Action::Niri(NiriAction::ToggleOverview);
        let mut device = mouse();
        bind(&mut device, thumb, held.clone());
        let shown = Shown::default();
        let view = surface_view(WINDOW, |cx| page::build_with(&device, &shown, cx));
        let inset = LengthPercentage::length(look::NESTED_INSET);
        let row = find(&view, row_key(Part::Binding(thumb, Slot::Double)));
        assert_eq!(row.ok_or("the double row")?.style.padding.left, inset);
        // A button the device keeps has none.
        let middle = find(&view, row_key(Part::Binding(ControlId(0x52), Slot::Double)));
        assert!(middle.is_none());
        let both = held.with_double(PlainAction::Niri(NiriAction::ToggleOverview));
        let both = both.ok_or("a chord carries a double press")?;
        let write = |device: &Device, slot, action| match Turmalina::plan(
            device,
            &shown,
            Part::Binding(thumb, slot),
            Edit::Action(action),
        ) {
            Some(Write::Binding { action, .. }) => Some(action),
            _ => None,
        };
        assert_eq!(
            write(&device, Slot::Double, overview.clone()),
            Some(both.clone())
        );
        bind(&mut device, thumb, both.clone());
        // A new first action keeps the second; "Nada" takes the second off.
        let button = Action::MouseButton(turmalina_core::MouseButton::Middle);
        let kept = button.with_double(PlainAction::Niri(NiriAction::ToggleOverview));
        assert_eq!(write(&device, Slot::Whole, button), kept);
        assert_eq!(write(&device, Slot::Double, Action::Nothing), Some(held));
        // A second press's menu offers no "device's own" entry: it would
        // mean "Nada" under another name.
        let target = Target {
            natural: None,
            gestures: true,
        };
        let menu = action_menu::build(&overview, target, true);
        let checked: Vec<&str> = flat(&menu.items)
            .iter()
            .filter(|item| item.kind == (MenuItemKind::Choice { current: true }))
            .map(|item| item.label.as_str())
            .collect();
        assert_eq!(checked, [copy::OVERVIEW]);
        assert!(menu
            .picks
            .iter()
            .all(|pick| *pick != Some(Pick::Set(Action::Default))));
        Ok(())
    }

    #[test]
    fn a_held_modifier_is_one_click_away() -> Result<(), Box<dyn std::error::Error>> {
        use turmalina_core::{action::Chord, KeyName};
        let target = Target {
            natural: Some(copy::natural_action(0x00c3)),
            gestures: true,
        };
        let sub_of = |menu: &action_menu::Menu| {
            menu.items
                .iter()
                .find(|item| item.label == copy::SUB_HOLD)
                .cloned()
        };
        let menu = action_menu::build(&Action::Default, target, false);
        let sub = sub_of(&menu).ok_or("the hold submenu")?;
        let labels: Vec<&str> = sub.submenu.iter().map(|i| i.label.as_str()).collect();
        let names: Vec<String> = [
            KeyName::SuperLeft,
            KeyName::CtrlLeft,
            KeyName::AltLeft,
            KeyName::ShiftLeft,
        ]
        .into_iter()
        .map(copy::key_name)
        .collect();
        assert_eq!(labels, names);
        let super_name = copy::key_name(KeyName::SuperLeft);
        let super_held = Action::Keys(Chord::new(vec![KeyName::SuperLeft])?);
        let items = flat(&menu.items);
        let at = items
            .iter()
            .position(|item| item.label == super_name)
            .ok_or("the item")?;
        assert_eq!(menu.picks[at], Some(Pick::Set(super_held.clone())));
        // Held, it is checked there and not under "Tecla o atajo".
        let menu = action_menu::build(&super_held, target, false);
        let checked: Vec<String> = flat(&menu.items)
            .iter()
            .filter(|item| item.kind == (MenuItemKind::Choice { current: true }))
            .map(|item| item.label.clone())
            .collect();
        assert_eq!(checked, [super_name]);
        let chord = flat(&menu.items)
            .into_iter()
            .find(|item| item.label == copy::KEY_OR_SHORTCUT)
            .ok_or("the chord item")?;
        assert_ne!(chord.kind, MenuItemKind::Choice { current: true });
        // A gesture's own menu has nothing to hold.
        let nested = action_menu::build(&Action::Default, target, true);
        assert!(sub_of(&nested).is_none());
        Ok(())
    }

    #[test]
    fn menu_checks_the_current_action() -> Result<(), Box<dyn std::error::Error>> {
        let target = Target {
            natural: Some(copy::natural_action(0x52)),
            gestures: false,
        };
        let current = Action::Niri(NiriAction::FocusWorkspaceUp);
        let menu = action_menu::build(&current, target, false);
        let items = flat(&menu.items);
        assert_eq!(items.len(), menu.picks.len());
        let checked: Vec<&str> = items
            .iter()
            .filter(|item| item.kind == (MenuItemKind::Choice { current: true }))
            .map(|item| item.label.as_str())
            .collect();
        assert_eq!(checked, [copy::WORKSPACE_UP]);
        let sub = menu
            .items
            .iter()
            .find(|item| item.label == copy::SUB_WORKSPACE)
            .ok_or("the submenu")?;
        assert!(sub
            .submenu
            .iter()
            .any(|item| item.label == copy::WORKSPACE_UP));
        let at = items
            .iter()
            .position(|item| item.label == copy::WORKSPACE_UP)
            .ok_or("the item")?;
        assert_eq!(menu.picks[at], Some(Pick::Set(current)));
        // The device's own meaning is checked when nothing else is.
        let menu = action_menu::build(&Action::Default, target, false);
        let checked: Vec<&MenuItem> = flat(&menu.items)
            .into_iter()
            .filter(|item| item.kind == (MenuItemKind::Choice { current: true }))
            .collect();
        assert_eq!(checked.len(), 1);
        assert_eq!(checked[0].label, copy::BUTTON_MIDDLE);
        Ok(())
    }

    #[test]
    fn chord_dialog_keeps_at_most_four() -> Result<(), Box<dyn std::error::Error>> {
        let mut dialog = ChordDialog::default();
        assert!(dialog.chord().is_none());
        dialog.press(&[
            KeyName::CtrlLeft,
            KeyName::ShiftLeft,
            KeyName::AltLeft,
            KeyName::A,
            KeyName::B,
        ]);
        assert_eq!(dialog.keys().len(), 4);
        assert_eq!(dialog.keys()[3], KeyName::A);
        assert_eq!(dialog.chord().map(|chord| chord.keys().len()), Some(4));
        // The next chord replaces it.
        dialog.press(&[KeyName::F5]);
        assert_eq!(dialog.chord(), Chord::new(vec![KeyName::F5]).ok());
        // Every shortcut of the table is a chord of at most four keys, and a
        // key `keys.rs` lacks says so.
        let shortcuts = dialogs::shortcuts();
        let mut unknown = 0;
        for shortcut in &shortcuts {
            match dialogs::captured(shortcut.id) {
                Some(Captured::Keys(keys)) => assert!((1..=4).contains(&keys.len())),
                Some(Captured::Unknown) => unknown += 1,
                None => return Err(format!("shortcut {} has no meaning", shortcut.id).into()),
            }
        }
        assert!(unknown > 0);
        Ok(())
    }

    #[test]
    fn command_field_splits_quoted_arguments() {
        let split = dialogs::split_argv;
        assert_eq!(
            split(r#"firefox --new-window "a b" c"#),
            ["firefox", "--new-window", "a b", "c"]
        );
        assert_eq!(split("  one   two  "), ["one", "two"]);
        // Nothing is expanded.
        assert_eq!(split("echo $HOME *.txt ~"), ["echo", "$HOME", "*.txt", "~"]);
        assert_eq!(split(r#"say "open"quote"#), ["say", "openquote"]);
        assert_eq!(split(r#"a "" b"#), ["a", "", "b"]);
        assert!(split("   ").is_empty());
        let dialog = CommandDialog {
            text: r#"notify-send "hello world""#.to_owned(),
        };
        assert_eq!(
            dialog.argv().map(|argv| argv.args().to_vec()).ok(),
            Some(vec!["notify-send".to_owned(), "hello world".to_owned()])
        );
        assert!(CommandDialog::default().argv().is_err());
    }

    #[test]
    fn own_mark_only_on_changed_rows() -> Result<(), Box<dyn std::error::Error>> {
        let device = mouse();
        let base = profiles::base_wheel(&device).ok_or("a wheel")?;
        let overlay = Field::Own(WheelSettings {
            threshold: 20,
            ..base.clone()
        });
        let own = profiles::wheel_own(&base, &overlay);
        assert_eq!(
            own,
            profiles::WheelOwn {
                threshold: true,
                ..Default::default()
            }
        );
        assert_eq!(
            profiles::wheel_own(&base, &Field::Inherit),
            profiles::WheelOwn::default()
        );
        let mut profiles = Profiles::new();
        profiles.insert(
            AppId::new("blender")?,
            Profile {
                wheel: overlay,
                ..Profile::default()
            },
        );
        let shown = Shown {
            tab: Tab::Pointer,
            scope: blender()?,
            profiles,
            ..Shown::default()
        };
        let view = surface_view(WINDOW, |cx| page::build_with(&device, &shown, cx));
        let words = texts_of(&view);
        let marks = words.iter().filter(|text| *text == copy::OWN).count();
        assert_eq!(marks, 1, "{words:?}");
        let inherited = words.iter().filter(|text| *text == copy::AS_IN_ALL).count();
        assert!(inherited >= 4, "{words:?}");
        // In "Todas las aplicaciones" nothing is marked.
        let view = surface_view(WINDOW, |cx| page::build_with(&device, &pointer_tab(), cx));
        assert!(!texts_of(&view).iter().any(|text| text == copy::OWN));
        Ok(())
    }

    #[test]
    fn threshold_is_dimmed_when_auto_is_off() {
        let mut device = mouse();
        with_wheel(&mut device, true);
        let view = surface_view(WINDOW, |cx| page::build_with(&device, &pointer_tab(), cx));
        let on = find(&view, row_key(Part::Threshold)).map(|row| row.opacity);
        assert_eq!(on, Some(1.0));
        with_wheel(&mut device, false);
        let view = surface_view(WINDOW, |cx| page::build_with(&device, &pointer_tab(), cx));
        let off = find(&view, row_key(Part::Threshold)).map(|row| row.opacity);
        assert_eq!(off, Some(opacity::DISABLED));
    }

    #[test]
    fn failed_set_restores_the_value() {
        let mut app = app_with(fake::devices());
        let id = mouse().id;
        let speed = |app: &Turmalina| {
            app.devices()
                .iter()
                .find(|device| device.id == id)
                .and_then(profiles::base_speed)
        };
        assert_eq!(speed(&app), Some(800));
        let undo = app.begin(&id, &Write::Set(SetValue::PointerSpeed(1600)));
        assert_eq!(speed(&app), Some(1600));
        assert!(matches!(undo, Undo::Capabilities(_)));
        let (changed, notice) =
            app.update(Message::Written(id.clone(), undo, Err("busy".into()), None));
        assert!(changed);
        assert_eq!(speed(&app), Some(800));
        assert_eq!(
            notice.map(|notice| notice.text),
            Some(copy::SET_FAILED.to_owned())
        );
        // An answer that is fine leaves what was shown.
        let undo = app.begin(&id, &Write::Set(SetValue::PointerSpeed(1200)));
        let (_, notice) = app.update(Message::Written(id.clone(), undo, Ok(()), None));
        assert!(notice.is_none());
        assert_eq!(speed(&app), Some(1200));
    }
}

mod hardware {
    use celestina_app::controls::segment_key;
    use turmalina_client::contract::{Candidate, PairingState, Side};
    use turmalina_core::{Action, Control, ControlId, NoiseMode, Rgb};

    use super::*;
    use crate::{
        app::{Edit, Message},
        colour::{self, ColourDialog},
        dialogs, look, pages,
        pages::parts::{Node, Part, Slot},
        pairing,
        source::{Fake, Source},
    };

    fn keyboard() -> Device {
        named("MX Keys S")
    }

    fn with_caps(mut device: Device, count: u16) -> Device {
        device.capabilities.push(Capability::Controls {
            controls: (0..count)
                .map(|at| Control {
                    id: ControlId(0x100 + at),
                    name: None,
                    gestures: false,
                    binding: Action::Default,
                })
                .collect(),
        });
        device
    }

    fn current_host(app: &Turmalina, device: &Device) -> Option<u8> {
        app.devices()
            .iter()
            .find(|candidate| candidate.id == device.id)?
            .capabilities
            .iter()
            .find_map(|capability| match capability {
                Capability::Hosts { current, .. } => Some(*current),
                _ => None,
            })
    }

    fn main_key(part: Part) -> Key {
        part.key(Node::Main)
    }

    fn row_of(part: Part) -> Key {
        Key::indexed("turmalina-row", part.code())
    }

    #[test]
    fn top_row_shows_seventeen_caps() {
        let device = with_caps(keyboard(), 17);
        let view = surface_view(WINDOW, |cx| page::build(&device, cx));
        let tree = laid_out(view.clone(), WINDOW);
        for at in 0..17u8 {
            let cap = rect_of(&tree, main_key(Part::Cap(at)));
            assert!((cap.w - look::KEY_CAP).abs() < 0.5, "cap {at}: {}", cap.w);
            assert!((cap.h - look::KEY_CAP).abs() < 0.5, "cap {at}: {}", cap.h);
        }
        assert!(find(&view, main_key(Part::Cap(17))).is_none());
        // The chosen cap's row stands under the caps; the others have none.
        let row = |at: u16| row_of(Part::Binding(ControlId(0x100 + at), Slot::Whole));
        assert!(find(&view, row(0)).is_some());
        assert!(find(&view, row(6)).is_none());
        let shown = page::Shown {
            top_key: 6,
            ..page::Shown::default()
        };
        let view = surface_view(WINDOW, |cx| page::build_with(&device, &shown, cx));
        assert!(find(&view, row(6)).is_some());
        assert!(find(&view, row(0)).is_none());
        assert!(texts_of(&view).contains(&copy::top_key_detail(7)));
        // A keyboard that publishes no controls has no caps at all.
        let bare = keyboard();
        let view = surface_view(WINDOW, |cx| page::build(&bare, cx));
        assert!(find(&view, main_key(Part::Cap(0))).is_none());
        // A click on a cap chooses it.
        let mut app = app_with(vec![device.clone()]);
        assert!(app.on_event(&UiEvent::Click(main_key(Part::Cap(3)))));
        let view = surface_view(WINDOW, |cx| page::build_with(&device, &app.shown(), cx));
        assert!(find(&view, row(3)).is_some());
    }

    #[test]
    fn empty_host_cannot_be_chosen() {
        let device = keyboard();
        let view = surface_view(WINDOW, |cx| page::build(&device, cx));
        let words = texts_of(&view);
        assert_eq!(words.iter().filter(|text| *text == copy::IN_USE).count(), 1);
        let empty = find(&view, main_key(Part::Host(2)));
        let paired = find(&view, main_key(Part::Host(1)));
        assert_eq!(empty.map(|button| button.interactive), Some(false));
        assert_eq!(paired.map(|button| button.interactive), Some(true));
        let mut app = app_with(vec![device.clone()]);
        assert!(!app.on_event(&UiEvent::Click(main_key(Part::Host(2)))));
        assert_eq!(current_host(&app, &device), Some(0));
        // The head's segment obeys the same rule.
        let head = segment_key(&page::hosts_key(), 2);
        assert!(!app.on_event(&UiEvent::Click(head)));
        assert_eq!(current_host(&app, &device), Some(0));
        // A paired slot is chosen.
        assert!(app.on_event(&UiEvent::Click(main_key(Part::Host(1)))));
        assert_eq!(current_host(&app, &device), Some(1));
    }

    fn mode_of(app: &Turmalina, device: &Device) -> Option<NoiseMode> {
        app.devices()
            .iter()
            .find(|candidate| candidate.id == device.id)?
            .capabilities
            .iter()
            .find_map(|capability| match capability {
                Capability::NoiseControl { mode, .. } => Some(*mode),
                _ => None,
            })
    }

    fn with_mode(device: &Device, to: NoiseMode) -> Device {
        let mut device = device.clone();
        for capability in &mut device.capabilities {
            if let Capability::NoiseControl { mode, .. } = capability {
                *mode = to;
            }
        }
        device
    }

    #[test]
    fn ambient_level_follows_the_mode() {
        let buds = named("Buds4 Pro");
        let level = row_of(Part::AmbientLevel);
        let opacity_of = |device: &Device| {
            let view = surface_view(WINDOW, |cx| page::build(device, cx));
            find(&view, level).map(|row| row.opacity)
        };
        assert_eq!(buds.kind, Kind::Earbuds);
        assert_eq!(
            opacity_of(&with_mode(&buds, NoiseMode::Anc)),
            Some(opacity::DISABLED)
        );
        assert_eq!(opacity_of(&with_mode(&buds, NoiseMode::Ambient)), Some(1.0));
        // Choosing "Sonido ambiente" lights the row.
        let mut app = app_with(vec![with_mode(&buds, NoiseMode::Anc)]);
        let ambient = segment_key(&main_key(Part::NoiseMode), 1);
        assert!(app.on_event(&UiEvent::Click(ambient)));
        assert_eq!(mode_of(&app, &buds), Some(NoiseMode::Ambient));
        let now = app.devices()[0].clone();
        assert_eq!(opacity_of(&now), Some(1.0));
        // A capability the daemon did not publish has no row.
        let mut plain = buds.clone();
        plain.capabilities.retain(|capability| {
            !matches!(
                capability,
                Capability::Equaliser { .. }
                    | Capability::WearPause { .. }
                    | Capability::Find { .. }
            )
        });
        for capability in &mut plain.capabilities {
            if let Capability::NoiseControl {
                conversation_detect,
                ..
            } = capability
            {
                *conversation_detect = None;
            }
        }
        let view = surface_view(WINDOW, |cx| page::build(&plain, cx));
        for part in [
            Part::Conversation,
            Part::Equaliser,
            Part::WearPause,
            Part::Find,
        ] {
            assert!(find(&view, main_key(part)).is_none(), "{part:?}");
        }
        assert!(find(&view, page::plate_key(Group::Sound)).is_none());
        assert!(find(&view, page::plate_key(Group::Other)).is_none());
        assert!(find(&view, main_key(Part::VolumeSwipe)).is_some());
    }

    fn xbox_pad(state: XboxState) -> Device {
        let mut pad = named("DualSense");
        pad.connected = true;
        for capability in &mut pad.capabilities {
            if let Capability::XboxMode { state: shown } = capability {
                *shown = state;
            }
        }
        pad
    }

    #[test]
    fn xbox_toggle_sends_the_value() {
        for (state, wanted) in [
            (XboxState::Off, true),
            (XboxState::On, false),
            (XboxState::PausedForSteam, false),
        ] {
            let set = pages::set_of(&xbox_pad(state), Part::XboxMode, &Edit::Toggle);
            assert_eq!(set, Some(SetValue::XboxMode(wanted)), "{state:?}");
        }
    }

    #[test]
    fn failed_shows_retry() {
        for state in [XboxState::On, XboxState::Failed] {
            let pad = xbox_pad(state);
            let view = surface_view(WINDOW, |cx| page::build(&pad, cx));
            let failed = state == XboxState::Failed;
            assert_eq!(find(&view, main_key(Part::XboxRetry)).is_some(), failed);
            assert_eq!(find(&view, main_key(Part::XboxMode)).is_some(), !failed);
            assert_eq!(
                texts_of(&view).contains(&copy::XBOX_FAILED.to_owned()),
                failed
            );
        }
    }

    #[test]
    fn busy_pad_keeps_the_switch_live() {
        let mut pad = xbox_pad(XboxState::On);
        pad.note = Some(Note::BusyElsewhere);
        let view = surface_view(WINDOW, |cx| page::build(&pad, cx));
        let plate = find(&view, page::plate_key(Group::Games));
        assert_eq!(plate.map(|plate| plate.opacity), Some(1.0));
        assert!(find(&view, main_key(Part::XboxMode)).is_some());
    }

    #[test]
    fn busy_gamepad_dims_three_plates() {
        let mut pad = named("DualSense");
        pad.connected = true;
        let plates = [Group::Light, Group::Triggers, Group::Vibration];
        let view = surface_view(WINDOW, |cx| page::build(&pad, cx));
        for group in plates {
            let plate = find(&view, page::plate_key(group));
            assert_eq!(plate.map(|plate| plate.opacity), Some(1.0), "{group:?}");
        }
        assert!(!texts_of(&view).contains(&copy::BUSY_ELSEWHERE.to_owned()));
        pad.note = Some(Note::BusyElsewhere);
        let view = surface_view(WINDOW, |cx| page::build(&pad, cx));
        for group in plates {
            let plate = find(&view, page::plate_key(group));
            assert_eq!(
                plate.map(|plate| plate.opacity),
                Some(opacity::DISABLED),
                "{group:?}"
            );
        }
        assert!(texts_of(&view).contains(&copy::BUSY_ELSEWHERE.to_owned()));
        // The head is not dimmed.
        assert_eq!(
            find(&view, page::head_key()).map(|head| head.opacity),
            Some(1.0)
        );
    }

    #[test]
    fn hex_field_rejects_other_text() {
        let green = Rgb {
            r: 0x3e,
            g: 0x91,
            b: 0xff,
        };
        assert_eq!(colour::parse_hex("#3e91ff"), Some(green));
        assert_eq!(colour::parse_hex("3E91FF"), Some(green));
        for bad in [
            "",
            "#",
            "#3e91f",
            "#3e91ffa",
            "#gggggg",
            " #3e91ff",
            "#3e91f\u{f1}",
            "##3e91ff",
        ] {
            assert_eq!(colour::parse_hex(bad), None, "{bad:?}");
        }
        let mut dialog = ColourDialog::new(green);
        assert!(!dialog.typed("#12"));
        assert_eq!(dialog.colour(), None);
        assert_eq!(dialog.rgb, green, "the last good colour stays");
        assert!(dialog.typed("#102030"));
        assert_eq!(
            dialog.colour(),
            Some(Rgb {
                r: 0x10,
                g: 0x20,
                b: 0x30
            })
        );
        assert!(!dialog.typed("#10203"));
        assert_eq!(dialog.colour(), None);
        // The dialog's own view says what is wrong and holds "Aceptar" back.
        let view = surface_view(WINDOW, |cx| colour::view(&dialog, cx));
        assert!(texts_of(&view).contains(&copy::COLOUR_HEX_BAD.to_owned()));
        let accept = find(&view, dialogs::accept_key());
        assert_eq!(accept.map(|button| button.interactive), Some(false));
    }

    fn dialog_texts(app: &Turmalina) -> Option<Vec<String>> {
        surface_view(WINDOW, |cx| app.dialog_view(cx)).map(|view| texts_of(&view))
    }

    #[test]
    fn pairing_modal_walks_its_states() {
        let mut app = app_with(fake::devices());
        assert!(dialog_texts(&app).is_none());
        assert!(app.on_event(&UiEvent::Click(side::add_key())));
        let searching = dialog_texts(&app).unwrap_or_default();
        for words in [
            copy::PAIR_TITLE,
            copy::PAIR_DETAIL,
            copy::PAIR_SEARCHING,
            copy::OPEN_CUPRITA,
            copy::CANCEL,
        ] {
            assert!(
                searching.iter().any(|text| text == words),
                "{words}: {searching:?}"
            );
        }
        let found = PairingState::Found {
            devices: vec![Candidate {
                name: "MX Keys Mini".to_owned(),
                kind: Kind::Keyboard,
                address: "aabbcc".to_owned(),
            }],
        };
        app.update(Message::Pairing(found));
        let words = dialog_texts(&app).unwrap_or_default();
        assert!(words.contains(&"MX Keys Mini".to_owned()), "{words:?}");
        assert!(words.contains(&copy::PAIR_FOUND.to_owned()));
        assert!(!words.contains(&copy::PAIR_SEARCHING.to_owned()));
        let view = surface_view(WINDOW, |cx| app.dialog_view(cx));
        assert!(view.is_some_and(|view| find(&view, pairing::candidate_key(0)).is_some()));
        let digits = PairingState::Passkey {
            digits: Some("481516".to_owned()),
            clicks: None,
        };
        app.update(Message::Pairing(digits));
        let words = dialog_texts(&app).unwrap_or_default();
        assert!(words.contains(&copy::PAIR_DIGITS.to_owned()), "{words:?}");
        let typed: String = words
            .iter()
            .filter(|text| text.len() == 1 && text.as_bytes()[0].is_ascii_digit())
            .cloned()
            .collect();
        assert_eq!(typed, "481516");
        let clicks = PairingState::Passkey {
            digits: None,
            clicks: Some(vec![Side::Left, Side::Right]),
        };
        app.update(Message::Pairing(clicks));
        let words = dialog_texts(&app).unwrap_or_default();
        for expected in [copy::PAIR_CLICKS, copy::SIDE_LEFT, copy::SIDE_RIGHT] {
            assert!(
                words.iter().any(|text| text == expected),
                "{expected}: {words:?}"
            );
        }
        app.update(Message::Pairing(PairingState::Done { slot: 2 }));
        let words = dialog_texts(&app).unwrap_or_default();
        assert!(words.contains(&copy::pair_done(2)), "{words:?}");
        assert!(words.contains(&copy::DONE.to_owned()));
        app.update(Message::Pairing(PairingState::Failed {
            reason: "timeout".to_owned(),
        }));
        let words = dialog_texts(&app).unwrap_or_default();
        for expected in [copy::PAIR_FAILED, "timeout", copy::RETRY, copy::CLOSE] {
            assert!(
                words.iter().any(|text| text == expected),
                "{expected}: {words:?}"
            );
        }
        // "Reintentar" searches again; "Cancelar" and "Cerrar" close it.
        assert!(app.on_event(&UiEvent::Click(pairing::retry_key())));
        let words = dialog_texts(&app).unwrap_or_default();
        assert!(
            words.contains(&copy::PAIR_SEARCHING.to_owned()),
            "{words:?}"
        );
        assert!(app.on_event(&UiEvent::Click(dialogs::cancel_key())));
        assert!(dialog_texts(&app).is_none());
        // The empty state's button opens it too.
        let mut empty = app_with(Vec::new());
        assert!(empty.on_event(&UiEvent::Click(empty::add_key())));
        assert!(dialog_texts(&empty).is_some());
    }

    #[test]
    fn solaar_plate_only_with_the_note() {
        let mut mouse = named("MX Master 3S");
        let view = surface_view(WINDOW, |cx| page::build(&mouse, cx));
        assert!(find(&view, page::solaar_key()).is_none());
        assert!(find(&view, page::recheck_key()).is_none());
        mouse.note = Some(Note::SolaarHoldsIt);
        let view = surface_view(WINDOW, |cx| page::build(&mouse, cx));
        assert!(find(&view, page::solaar_key()).is_some());
        let button = find(&view, page::recheck_key());
        assert_eq!(button.map(|button| button.interactive), Some(true));
        let words = texts_of(&view);
        for expected in [copy::SOLAAR_TITLE, copy::SOLAAR_DETAIL, copy::RECHECK] {
            assert!(words.iter().any(|text| text == expected), "{expected}");
        }
        // The plates are there, dimmed; the head is not.
        let plate = find(&view, page::plate_key(Group::Buttons));
        assert_eq!(plate.map(|plate| plate.opacity), Some(opacity::DISABLED));
        assert_eq!(
            find(&view, page::head_key()).map(|head| head.opacity),
            Some(1.0)
        );
        // The plate stands above the head.
        let tree = laid_out(view, WINDOW);
        assert!(rect_of(&tree, page::solaar_key()).y < rect_of(&tree, page::head_key()).y);
        // "Volver a comprobar" is the daemon's `Recheck()`.
        let fake = Fake::new();
        assert!(fake.recheck().is_ok());
        assert_eq!(fake.calls(), vec!["recheck".to_owned()]);
    }
}

#[test]
fn a_dragged_slider_sends_one_write_at_a_time() -> Result<(), &'static str> {
    use crate::app::{Lane, Lanes, Undo, Write};
    use turmalina_core::SetValue;
    let id = DeviceId::logitech(0xb034, 1);
    let speed = |v| Write::Set(SetValue::PointerSpeed(v));
    let undo = || Undo::Capabilities(Vec::new());
    let lane = Lane::of(&id, &speed(0)).ok_or("a set has a lane")?;
    let mut lanes = Lanes::default();
    let first = lanes.start(lane.clone(), speed(900), undo());
    assert_eq!(first.map(|(w, _)| w), Some(speed(900)));
    assert!(lanes.start(lane.clone(), speed(1000), undo()).is_none());
    assert!(lanes.start(lane.clone(), speed(1100), undo()).is_none());
    // The answer to 900 sends only the newest, 1100; its answer ends the lane.
    assert_eq!(lanes.finish(&lane).map(|(w, _)| w), Some(speed(1100)));
    assert!(lanes.finish(&lane).is_none());
    let again = lanes.start(lane, speed(1200), undo());
    assert_eq!(again.map(|(w, _)| w), Some(speed(1200)));
    Ok(())
}

#[test]
fn title_is_the_section() {
    let bar_words = |app: &Turmalina| {
        let view = surface_view(WINDOW, |cx| app.window(cx));
        view.children.first().map(texts_of).unwrap_or_default()
    };
    // No device: the section's name, not the application's again.
    let bar = bar_words(&app_with(Vec::new()));
    assert!(bar.contains(&copy::SECTION.to_owned()), "{bar:?}");
    // The brand is the one place the app's name stands.
    assert_eq!(
        bar.iter().filter(|text| *text == copy::APP_NAME).count(),
        1,
        "{bar:?}"
    );
    // The daemon away: same.
    let mut down = app_with(Vec::new());
    down.apply(Reading {
        seq: 2,
        devices: Err("sin servicio".to_owned()),
    });
    let bar = bar_words(&down);
    assert!(bar.contains(&copy::SECTION.to_owned()), "{bar:?}");
    assert_eq!(bar.iter().filter(|text| *text == copy::APP_NAME).count(), 1);
}

#[test]
fn side_list_is_the_shared_nav() -> Result<(), String> {
    use celestina_app::nav;
    let devices = fake::devices();
    let app = app_with(devices.clone());
    let view = surface_view(WINDOW, |cx| app.window(cx));
    let tree = laid_out(view.clone(), WINDOW);
    let ordered = side::order(&devices);
    // One kit item per device, keyed by place; the groups are not items.
    for (at, device) in ordered.iter().enumerate() {
        assert_eq!(
            side::row_key(&devices, &device.id),
            Some(nav::item_key_at(side::PREFIX, at))
        );
        let row = find(&view, nav::item_key_at(side::PREFIX, at)).ok_or("row")?;
        // A device without a connection is dimmed; a connected one is not.
        assert_eq!(row.opacity < 1.0, !device.connected, "{}", device.name);
        assert_eq!(
            side::device_of(&devices, nav::item_key_at(side::PREFIX, at)).map(|d| &d.id),
            Some(&device.id)
        );
    }
    assert!(find(&view, nav::item_key_at(side::PREFIX, ordered.len())).is_none());
    // The selected device sits under the kit's marker.
    assert!(find(&view, nav::marker_key(side::PREFIX)).is_some());
    // Narrow: the rail, 56 wide, with the device rows still there.
    let narrow = (600.0, 740.0);
    let rail = surface_view(narrow, |cx| app.window(cx));
    let rail_tree = laid_out(rail.clone(), narrow);
    assert_eq!(
        rect_of(&rail_tree, nav::root_key(side::PREFIX)).w,
        nav::plate_width(&Theme::dark(), nav::NavMode::Rail)
    );
    assert!(find(&rail, nav::item_key_at(side::PREFIX, 0)).is_some());
    assert!(rect_of(&tree, side::add_key()).w > rect_of(&rail_tree, side::add_key()).w);
    Ok(())
}

#[test]
fn add_device_is_the_nav_footer() {
    let app = app_with(fake::devices());
    let view = surface_view(WINDOW, |cx| app.window(cx));
    let tree = laid_out(view, WINDOW);
    let add = rect_of(&tree, side::add_key());
    let plate = rect_of(&tree, celestina_app::nav::root_key(side::PREFIX));
    // A capsule button at the foot of the card, inside it.
    assert!(add.x >= plate.x && add.x + add.w <= plate.x + plate.w);
    assert!(add.y + add.h <= plate.y + plate.h);
    assert!(
        plate.y + plate.h - (add.y + add.h) < 2.0 * celestina_tokens::generated::spacing::SM + 1.0
    );
    assert_eq!(
        plate.w,
        celestina_app::nav::plate_width(&Theme::dark(), celestina_app::nav::NavMode::List)
    );
}

#[test]
fn nav_footer_elides() {
    let theme = Theme::dark().scaled(1.3);
    let tree = celestina_ui::Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WINDOW,
        text_scale: 1.3,
        reduced_motion: true,
    };
    let app = app_with(fake::devices());
    let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx| app.window(cx));
    let add = find(&view, side::add_key()).unwrap_or(&view);
    let laid = laid_out(surface_view(WINDOW, |cx| app.window(cx)), WINDOW);
    let room = celestina_app::nav::footer_room(&theme);
    assert!(rect_of(&laid, side::add_key()).w <= room + 0.5);
    let name = add.label.as_ref().map(|l| l.as_str().to_owned());
    assert_eq!(name.as_deref(), Some(copy::ADD_DEVICE));
}

#[test]
fn unavailable_is_a_state() {
    let mut app = app_with(Vec::new());
    app.apply(Reading {
        seq: 2,
        devices: Err("sin servicio".to_owned()),
    });
    let view = surface_view(WINDOW, |cx| app.window(cx));
    let shown = texts_of(&view);
    assert!(shown.contains(&copy::SERVICE_DOWN.to_owned()));
    let tree = laid_out(view, WINDOW);
    assert!(tree.node_by_key(Key::named("turmalina/state")).is_some());
}

/// What `every_page_fits` lays out: the window of an app, or a dialog view
/// in the modal layer.
enum Fit {
    Window(Box<Turmalina>),
    Dialog(Box<dyn Fn(&ViewCx<'_>) -> View>),
}

fn fit_view(fit: &Fit, theme: &Theme, size: (f32, f32)) -> View {
    use celestina_app::controls::testing::fit::dialog;
    let seed = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &seed, Instant::now(), |cx| match fit {
        Fit::Window(app) => app.window(cx),
        Fit::Dialog(build) => dialog(build(cx), size, theme),
    })
}

#[test]
fn every_page_fits() {
    use crate::{
        colour::{self, ColourDialog},
        dialogs::{self, ChordDialog, CommandDialog},
    };
    use celestina_app::controls::{
        segment_key,
        testing::fit::{check_fit, starts_at_title, FIT_SIZES},
    };
    use turmalina_client::contract::{Candidate, PairingState, Side};
    use turmalina_core::{KeyName, Rgb};

    let mut cases: Vec<(String, Fit)> = Vec::new();

    // Every device the side list reaches, on every tab it has.
    for device in fake::devices() {
        let tabs = if page::has_tabs(&device) { 2 } else { 1 };
        for tab in 0..tabs {
            let mut app = app_with(fake::devices());
            app.select(device.id.clone());
            app.on_event(&UiEvent::Click(segment_key(&page::tabs_key(), tab)));
            cases.push((
                format!("{} tab {tab}", device.name),
                Fit::Window(Box::new(app)),
            ));
        }
    }
    for state in [XboxState::On, XboxState::PausedForSteam, XboxState::Failed] {
        let mut devices = fake::devices();
        let mut id = None;
        for device in &mut devices {
            for capability in &mut device.capabilities {
                if let Capability::XboxMode { state: shown } = capability {
                    *shown = state;
                    device.connected = true;
                    id = Some(device.id.clone());
                }
            }
        }
        let mut app = app_with(devices);
        if let Some(id) = id {
            app.select(id);
        }
        cases.push((format!("xbox {state:?}"), Fit::Window(Box::new(app))));
    }
    cases.push((
        "no devices".to_owned(),
        Fit::Window(Box::new(app_with(Vec::new()))),
    ));

    // The pairing dialog in each of its states.
    let found = PairingState::Found {
        devices: vec![Candidate {
            name: "MX Keys Mini".to_owned(),
            kind: Kind::Keyboard,
            address: "aabbcc".to_owned(),
        }],
    };
    let digits = PairingState::Passkey {
        digits: Some("481516".to_owned()),
        clicks: None,
    };
    let clicks = PairingState::Passkey {
        digits: None,
        clicks: Some(vec![Side::Left, Side::Right]),
    };
    let failed = PairingState::Failed {
        reason: "timeout".to_owned(),
    };
    for (name, state) in [
        ("pairing found", Some(found)),
        ("pairing digits", Some(digits)),
        ("pairing clicks", Some(clicks)),
        ("pairing done", Some(PairingState::Done { slot: 2 })),
        ("pairing failed", Some(failed)),
        ("pairing searching", None),
    ] {
        let mut app = app_with(fake::devices());
        app.on_event(&UiEvent::Click(side::add_key()));
        if let Some(state) = state {
            app.update(crate::app::Message::Pairing(state));
        }
        let build = move |cx: &ViewCx<'_>| {
            app.dialog_view(cx)
                .unwrap_or_else(|| celestina_ui::view::col(Key::named("no-pairing-dialog")))
        };
        cases.push((name.to_owned(), Fit::Dialog(Box::new(build))));
    }

    // The editors of a button's action and of the gamepad's light.
    let mut chord = ChordDialog::default();
    chord.press(&[
        KeyName::CtrlLeft,
        KeyName::ShiftLeft,
        KeyName::AltLeft,
        KeyName::A,
    ]);
    cases.push((
        "chord".to_owned(),
        Fit::Dialog(Box::new(move |cx| dialogs::chord_view(&chord, cx))),
    ));
    let command = CommandDialog::default();
    cases.push((
        "command".to_owned(),
        Fit::Dialog(Box::new(move |cx| dialogs::command_view(&command, cx))),
    ));
    let mut colour_dialog = ColourDialog::new(Rgb {
        r: 0x3e,
        g: 0x91,
        b: 0xff,
    });
    colour_dialog.typed("#12");
    cases.push((
        "colour".to_owned(),
        Fit::Dialog(Box::new(move |cx| colour::view(&colour_dialog, cx))),
    ));

    let min_size = window_options(None, false).min_size.unwrap_or_default();
    let min_size = (min_size.0 as f32, min_size.1 as f32);
    for (name, fit) in &cases {
        let build = |theme: &Theme, size| fit_view(fit, theme, size);
        assert_eq!(check_fit(&build, min_size), vec![], "{name}");
        // A device's page starts on the title's line.
        if matches!(fit, Fit::Window(_)) {
            for size in FIT_SIZES {
                let tree = laid_out(fit_view(fit, &Theme::dark(), size), size);
                let column = Key::named("turmalina-column");
                assert_eq!(
                    starts_at_title(&tree, column, size.0),
                    None,
                    "{name} at {size:?}"
                );
            }
        }
    }
}

/// The page of a keyboard with the preview's seventeen caps.
fn top_row_caps(chosen: usize) -> View {
    let mut keyboard = named("MX Keys S");
    keyboard.capabilities.push(Capability::Controls {
        controls: (0..17)
            .map(|at| Control {
                id: ControlId(0x100 + at),
                name: None,
                gestures: false,
                binding: Action::Default,
            })
            .collect(),
    });
    let shown = page::Shown {
        top_key: chosen,
        ..page::Shown::default()
    };
    surface_view(WINDOW, |cx| page::build_with(&keyboard, &shown, cx))
}

#[test]
fn a_selected_key_has_an_outline() {
    let view = top_row_caps(1);
    let outline_of = |at: u8| {
        let key = Part::Cap(at).key(Node::Main);
        // The selected mark's key, as `pieces::tile_selected` names it.
        find(&view, Key::named(&format!("{key:?}/chosen-outline")))
    };
    assert!(outline_of(1).is_some());
    assert!(outline_of(0).is_none());
}

#[test]
fn icon_keys_have_a_label() {
    let view = top_row_caps(0);
    for at in 0..17u8 {
        let cap = find(&view, Part::Cap(at).key(Node::Main));
        let label = cap.and_then(|cap| cap.label.as_ref());
        assert_eq!(
            label.map(|label| label.as_str()),
            copy::top_key_name(usize::from(at))
        );
    }
}

#[test]
fn removing_a_profile_asks_first() -> Result<(), Box<dyn std::error::Error>> {
    use crate::app::Write;
    use celestina_app_pieces::{cancel_key, confirm_key};
    use turmalina_core::AppId;

    let device = named("MX Master 3S");
    let mut app = app_with(vec![device.clone()]);
    app.begin(&device.id, &Write::AddProfile(AppId::new("blender")?));
    let open = |app: &mut Turmalina| {
        app.on_event(&UiEvent::Click(page::scope_key()));
        app.take_menu().map(|(_, items)| items).unwrap_or_default()
    };
    let pick = |app: &mut Turmalina, label: &str| {
        let at = open(app).iter().position(|item| item.label == label);
        at.map(|at| app.picked(at))
    };
    let dialog = |app: &Turmalina| surface_view(WINDOW, |cx| app.dialog_view(cx));
    let kept = |app: &mut Turmalina| open(app).iter().any(|item| item.label == "blender");
    let remove = copy::remove_profile("blender");
    pick(&mut app, "blender").ok_or("the profile")?;

    pick(&mut app, &remove).ok_or("the item")?;
    let view = dialog(&app).ok_or("it asks")?;
    assert!(texts_of(&view).contains(&copy::remove_profile_title("blender")));
    let buttons = |key| find(&view, key).is_some();
    assert!(buttons(cancel_key("remove-profile")) && buttons(confirm_key("remove-profile")));
    // Removing would take the selector back to the base.
    let window = surface_view(WINDOW, |cx| app.window(cx));
    assert!(texts_of(&window).iter().any(|text| text == "blender"));

    app.on_event(&UiEvent::Click(cancel_key("remove-profile")));
    assert!(dialog(&app).is_none() && kept(&mut app));

    pick(&mut app, &remove).ok_or("the item")?;
    app.on_event(&UiEvent::Click(confirm_key("remove-profile")));
    assert!(dialog(&app).is_none() && !kept(&mut app));
    Ok(())
}

#[test]
fn a_long_device_name_gives_way_before_the_bar_controls() {
    let mut mouse = named("MX Master 3S");
    mouse.name = "Logitech G502 HERO Gaming Mouse".to_owned();
    let mut app = app_with(vec![mouse.clone()]);
    app.select(mouse.id.clone());
    let tabs = crate::page::tabs_key();
    let scope = crate::page::scope_key();
    let wide = (1600.0, 700.0);
    let tree = laid_out(surface_view(wide, |cx| app.window(cx)), wide);
    let (tabs_w, scope_w) = (rect_of(&tree, tabs).w, rect_of(&tree, scope).w);
    for width in [720.0, 800.0] {
        let size = (width, 700.0);
        let tree = laid_out(surface_view(size, |cx| app.window(cx)), size);
        let (tabs_at, scope_at) = (rect_of(&tree, tabs), rect_of(&tree, scope));
        assert_eq!(tabs_at.w, tabs_w, "{width}: the tabs keep their width");
        assert_eq!(scope_at.w, scope_w, "{width}: the selector keeps its width");
        assert!(scope_at.x + scope_at.w <= width, "{width}: {scope_at:?}");
    }
}
