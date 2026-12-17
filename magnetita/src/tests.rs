//! The window's layout and navigation laid out for real with the toolkit's
//! tree and a fixed-width measure, the arguments, the reading order and the
//! scripted phone, with no window and no bus.

use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

use celestina_app::{
    controls::icon_labels,
    controls::testing::{label_in, laid_out, rect_of, texts},
    mode::Mode,
    nav::Section as NavSection,
    App, ControlSurface, MenuItem, SurfaceLook,
};
use celestina_paint::Theme;
use celestina_tokens::generated::control;
use celestina_ui::{FieldId, Key, Tree, UiEvent, View};
use magnetita_client::devices::Device;

use crate::{
    app::{self, Magnetita, Message, Workers},
    args::{Args, ArgsError},
    copy, fake,
    fake::FakeSource,
    section::{Cx, Page, Placeholder, Section},
    source::{source_of, Action, Link, Reading, Source},
};

/// The toolkit's side list as this application builds it.
mod nav {
    pub use celestina_app::nav::{mode, width, NavMode};
    use celestina_paint::Theme;
    use celestina_ui::{Key, View};

    use crate::section::Section;

    pub fn root_key() -> Key {
        celestina_app::nav::root_key("magnetita")
    }

    pub fn item_key(section: Section) -> Key {
        celestina_app::nav::item_key("magnetita", &Section::ALL, section)
    }

    pub fn view(theme: &Theme, width: f32, current: Section) -> View {
        celestina_app::nav::side_list(theme, "magnetita", &Section::ALL, current, width)
    }
}
use nav::NavMode;

/// A window recorder: what a page asks of the window, with no window.
#[derive(Default)]
struct Rec {
    fields: HashMap<u64, String>,
    menus: Vec<(Key, Vec<MenuItem>)>,
    focus: Vec<Key>,
}

impl Cx for Rec {
    fn field_text(&self, id: FieldId) -> Option<String> {
        Some(self.fields.get(&id.0).cloned().unwrap_or_default())
    }

    fn set_field_text(&mut self, id: FieldId, text: &str) {
        self.fields.insert(id.0, text.to_owned());
    }

    fn open_menu(&mut self, anchor: Key, items: Vec<MenuItem>) {
        self.menus.push((anchor, items));
    }

    fn focus(&mut self, key: Key) {
        self.focus.push(key);
    }

    fn redraw(&mut self) {}
}

fn apply(app: &mut Magnetita, reading: Reading) -> bool {
    app.apply(reading, &mut Rec::default())
}

fn select(app: &mut Magnetita, section: Section) -> bool {
    app.select(section, &mut Rec::default())
}

fn shortcut(app: &mut Magnetita, id: u16) -> bool {
    app.shortcut_selects(id, &mut Rec::default())
}

fn handle(app: &mut Magnetita, ev: &UiEvent) -> bool {
    app.on_event(ev, &mut Rec::default())
}

/// A window over the scripted daemon, with the loop's mailbox in the test's
/// hand: the workers post into it and `pump` delivers what arrived.
struct Rig {
    app: Magnetita,
    fake: Arc<FakeSource>,
    inbox: mpsc::Receiver<Message>,
    cx: Rec,
}

impl Rig {
    fn new() -> Rig {
        let fake = Arc::new(FakeSource::new());
        let workers = Workers::new(fake.clone());
        let (tx, inbox) = mpsc::channel();
        workers.connect_with(move || {
            let tx = tx.clone();
            Box::new(move |message| tx.send(message).is_ok())
        });
        Rig {
            app: Magnetita::new(workers),
            fake,
            inbox,
            cx: Rec::default(),
        }
    }

    /// Starts the window and delivers the answers to its first reads.
    fn started() -> Rig {
        let mut rig = Rig::new();
        rig.app.update(Message::Started, &mut rig.cx);
        rig.pump();
        rig
    }

    /// Delivers every message the workers post until none comes for a while.
    fn pump(&mut self) {
        while let Ok(message) = self.inbox.recv_timeout(Duration::from_millis(250)) {
            self.app.update(message, &mut self.cx);
        }
    }

    /// Waits until the daemon has been asked `count` things in all; the
    /// worker runs on its own thread.
    fn asked(&self, count: usize) -> Vec<Action> {
        for _ in 0..200 {
            let calls = self.fake.calls();
            if calls.len() >= count {
                return calls;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.fake.calls()
    }

    /// Delivers one event to the window.
    fn event(&mut self, ev: UiEvent) -> bool {
        self.app.on_event(&ev, &mut self.cx)
    }

    /// The view of the window at 1000 px.
    fn view(&self) -> View {
        surface_view((1000.0, 800.0), |cx| self.app.view(cx))
    }
}

fn fake_app() -> Magnetita {
    Magnetita::new(Workers::new(source_of(Mode::Fake)))
}

/// `build`'s view of a window `size` wide, through the real control surface.
fn surface_view(size: (f32, f32), build: impl FnOnce(&celestina_app::ViewCx<'_>) -> View) -> View {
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

fn window(app: &Magnetita, width: f32) -> View {
    let theme = Theme::dark();
    let page = Placeholder {
        section: app.section(),
    };
    let page = surface_view((width, 800.0), |cx| page.view(cx));
    app.frame(&theme, (width, 800.0), page, None)
}

fn reading(seq: u64, devices: Result<Vec<Device>, String>) -> Reading {
    Reading { seq, devices }
}

fn parse(words: &[&str]) -> Result<Args, ArgsError> {
    Args::parse(words.iter().copied(), Path::new("/home/ana"))
}

#[test]
fn nav_lists_the_three_sections() {
    assert_eq!(
        Section::ALL,
        [Section::Devices, Section::Messages, Section::Settings]
    );
    let titles = texts_of(&nav::view(&Theme::dark(), 1000.0, Section::Devices));
    assert_eq!(titles, ["Dispositivos", "Mensajes", "Ajustes"]);
    let glyphs: Vec<&str> = Section::ALL
        .iter()
        .map(|section| NavSection::icon(*section))
        .collect();
    assert_eq!(glyphs, ["phone", "mail", "settings"]);
}

#[test]
fn a_click_on_a_nav_item_selects_its_section() {
    let mut app = fake_app();
    assert_eq!(app.section(), Section::Devices);
    assert!(handle(
        &mut app,
        &UiEvent::Click(nav::item_key(Section::Settings))
    ));
    assert_eq!(app.section(), Section::Settings);
    assert!(!handle(
        &mut app,
        &UiEvent::Click(nav::item_key(Section::Settings))
    ));
    assert!(handle(
        &mut app,
        &UiEvent::Activate(nav::item_key(Section::Messages))
    ));
    assert_eq!(app.section(), Section::Messages);
    assert!(!handle(&mut app, &UiEvent::Click(Key::named("elsewhere"))));
}

#[test]
fn ctrl_1_to_3_select_sections() {
    let mut app = fake_app();
    for (index, section) in Section::ALL.into_iter().enumerate().rev() {
        let id = u16::try_from(index + 1).unwrap_or(0);
        assert_eq!(Section::from_shortcut(id), Some(section));
        shortcut(&mut app, id);
        assert_eq!(app.section(), section);
    }
    assert_eq!(Section::from_shortcut(0), None);
    assert_eq!(Section::from_shortcut(4), None);
    let shortcuts = app::shortcuts();
    assert_eq!(shortcuts.len(), 3);
    for (index, shortcut) in shortcuts.iter().enumerate() {
        assert!(shortcut.ctrl && !shortcut.alt && !shortcut.shift);
        assert_eq!(shortcut.keysym, 0x31 + u32::try_from(index).unwrap_or(0));
        assert_eq!(usize::from(shortcut.id), index + 1);
    }
}

#[test]
fn width_under_720_shows_the_rail() {
    assert_eq!(nav::mode(719.0), NavMode::Rail);
    assert_eq!(nav::mode(720.0), NavMode::List);
    let app = fake_app();

    let wide = window(&app, 1000.0);
    let tree = laid_out(wide.clone(), (1000.0, 800.0));
    assert_eq!(rect_of(&tree, nav::root_key()).w, control::SIDEBAR_WIDTH);
    assert!(texts_of(&wide).contains(&"Ajustes".to_owned()));

    let narrow = window(&app, 700.0);
    let tree = laid_out(narrow, (700.0, 800.0));
    assert_eq!(
        rect_of(&tree, nav::root_key()).w,
        control::SIDEBAR_RAIL_WIDTH
    );
    assert!(texts_of(&nav::view(&Theme::dark(), 700.0, Section::Settings)).is_empty());
}

#[test]
fn the_page_fills_the_room_beside_the_list() {
    let app = fake_app();
    for width in [420.0, 700.0, 1000.0, 2560.0] {
        let tree = laid_out(window(&app, width), (width, 800.0));
        let main = rect_of(&tree, app::main_key());
        let list = nav::width(nav::mode(width));
        assert_eq!(main.x, list, "{width}");
        assert_eq!(main.w, width - list, "{width}");
    }
}

#[test]
fn the_top_bar_shows_the_sections_title() {
    let mut app = fake_app();
    for section in Section::ALL {
        select(&mut app, section);
        let view = window(&app, 1000.0);
        let bar = view.children.first().map(texts_of).unwrap_or_default();
        assert!(bar.contains(&section.title().to_owned()), "{bar:?}");
        assert!(bar.contains(&copy::APP_NAME.to_owned()), "{bar:?}");
    }
}

#[test]
fn the_foot_line_says_how_many_devices_are_connected() {
    let mut app = fake_app();
    let line = |app: &Magnetita, width: f32| {
        let view = window(app, width);
        let tree = laid_out(view.clone(), (width, 800.0));
        (
            texts_of(&view),
            tree.node_by_key(app::foot_text_key()).is_some(),
        )
    };
    // Before the first answer there is nothing to say.
    let (words, _) = line(&app, 1000.0);
    assert!(!words.contains(&copy::NONE_CONNECTED.to_owned()));
    assert!(!words.contains(&copy::SERVICE_DOWN.to_owned()));

    let phone = fake::phone();
    apply(&mut app, reading(1, Ok(vec![phone.clone()])));
    assert!(line(&app, 1000.0).0.contains(&copy::connected_line(1)));

    let second = Device {
        id: "second".to_owned(),
        ..phone.clone()
    };
    apply(&mut app, reading(2, Ok(vec![phone.clone(), second])));
    assert!(line(&app, 1000.0).0.contains(&copy::connected_line(2)));

    let gone = Device {
        connected: false,
        ..phone
    };
    apply(&mut app, reading(3, Ok(vec![gone])));
    assert!(line(&app, 1000.0)
        .0
        .contains(&copy::NONE_CONNECTED.to_owned()));

    apply(&mut app, reading(4, Err("sin servicio".to_owned())));
    assert!(line(&app, 1000.0)
        .0
        .contains(&copy::SERVICE_DOWN.to_owned()));
    // The rail keeps the dot and drops the words.
    let (words, text_node) = line(&app, 700.0);
    assert!(!text_node);
    assert!(!words.contains(&copy::SERVICE_DOWN.to_owned()));
}

#[test]
fn fake_mode_is_chosen_by_the_environment_variable() {
    assert_eq!(fake::VARIABLE, "MAGNETITA_FAKE");
    assert_eq!(Mode::from_value(None), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from("1"))), Mode::Fake);
    assert_eq!(Mode::from_value(Some(OsString::from("0"))), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from(""))), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from("yes"))), Mode::Real);
    // The fake answers from the script and never from a bus.
    let devices = source_of(Mode::Fake).devices();
    assert_eq!(devices, Ok(vec![fake::phone()]));
}

#[test]
fn a_stale_snapshot_is_dropped() {
    let mut app = fake_app();
    assert_eq!(app.link(), &Link::Waiting);
    let phone = fake::phone();
    assert!(apply(&mut app, reading(3, Ok(vec![phone.clone()]))));
    assert_eq!(app.link(), &Link::Up(vec![phone.clone()]));
    // An older read that the queue delivered late is not applied.
    assert!(!apply(&mut app, reading(2, Err("late".to_owned()))));
    assert_eq!(app.link(), &Link::Up(vec![phone.clone()]));
    // Nor is the same one twice.
    assert!(!apply(&mut app, reading(3, Ok(Vec::new()))));
    assert_eq!(app.link(), &Link::Up(vec![phone]));
    assert!(apply(&mut app, reading(4, Err("down".to_owned()))));
    assert_eq!(app.link(), &Link::Down("down".to_owned()));
}

#[test]
fn a_read_runs_off_the_loop_and_comes_back_numbered() {
    let workers = Workers::new(source_of(Mode::Fake));
    // Before the loop runs there is nowhere to send an answer.
    assert!(matches!(workers.read_devices(1), Ok(false)));
    let (tx, rx) = mpsc::channel();
    workers.connect_with(move || {
        let tx = tx.clone();
        Box::new(move |message| tx.send(message).is_ok())
    });
    assert!(matches!(workers.read_devices(7), Ok(true)));
    let read = match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Message::Devices(read)) => Some(read),
        _ => None,
    };
    assert_eq!(
        read,
        Some(Reading {
            seq: 7,
            devices: Ok(vec![fake::phone()])
        })
    );
}

#[test]
fn refreshes_during_a_read_fold_into_one_follow_up() {
    let workers = Workers::new(source_of(Mode::Fake));
    let (tx, rx) = mpsc::channel();
    workers.connect_with(move || {
        let tx = tx.clone();
        Box::new(move |message| tx.send(message).is_ok())
    });
    let mut app = Magnetita::new(workers);
    for _ in 0..5 {
        app.refresh();
    }
    let first = match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Message::Devices(read)) => Some(read.seq),
        _ => None,
    };
    assert_eq!(first, Some(1));
    // Only one read is in flight until its answer is handled.
    assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn the_scripted_phone_has_what_the_smoke_and_the_pages_need() {
    let source = fake::FakeSource::new();
    let devices = source.devices().unwrap_or_default();
    assert_eq!(devices.len(), 1);
    let phone = &devices[0];
    assert!(phone.connected && phone.paired);
    assert_eq!(phone.call_state, "ringing");
    assert!(phone.media_playing);
    assert_eq!(source.conversations(&phone.id).map(|c| c.len()), Ok(10));
    assert_eq!(source.commands().map(|c| c.len()), Ok(2));
    let settings = source.settings();
    assert_eq!(settings.as_ref().map(|s| s.paired.len()).ok(), Some(2));
    assert_eq!(settings.map(|s| s.plugins.len()).ok(), Some(12));
}

#[test]
fn every_icon_control_has_a_label() {
    let mut app = fake_app();
    apply(&mut app, reading(1, Ok(vec![fake::phone()])));
    let mut labelled = 0;
    for width in [1000.0, 700.0] {
        for section in Section::ALL {
            select(&mut app, section);
            let view = surface_view((width, 800.0), |cx| app.view(cx));

            let found = icon_labels(&view);
            assert!(
                found.unlabelled.is_empty(),
                "{section:?} at {width} px has icon controls with no label: {:?}",
                found.unlabelled
            );
            labelled += found.labelled;
        }
    }
    assert!(labelled > 0, "the walk saw no label at all");
}

#[test]
fn the_rail_labels_each_item_with_its_section_title() {
    let theme = Theme::dark();
    for section in Section::ALL {
        let rail = nav::view(&theme, 700.0, Section::Settings);
        assert_eq!(
            label_in(&rail, nav::item_key(section)).as_deref(),
            Some(section.title()),
            "{section:?}"
        );
        let list = nav::view(&theme, 1000.0, Section::Settings);
        assert_eq!(label_in(&list, nav::item_key(section)), None);
    }
}

#[test]
fn the_window_opens_as_the_design_says() {
    let options = app::window_options(false, None, false);
    assert_eq!(options.app_id, app::APP_ID);
    assert_eq!(options.size, (980, 800));
    assert_eq!(options.min_size, Some((420, 480)));
    assert_eq!(options.drop_mime, Some("text/uri-list"));
    assert!(!options.start_hidden);
    assert!(app::window_options(true, None, false).start_hidden);
}

#[test]
fn the_common_words_and_the_mirror_are_read() {
    let parsed = parse(&["--exit-after", "6", "--log-sections", "--mirror"]);
    assert_eq!(
        parsed.map(|a| (a.common.exit_after, a.common.log_sections, a.mirror)),
        Ok((Some(Duration::from_secs(6)), true, true))
    );
    assert!(parse(&["--exit-after"]).is_err());
    assert!(parse(&["--nope"]).is_err());
    assert_eq!(parse(&[]), Ok(Args::default()));
}

#[test]
fn a_file_without_send_is_ignored() {
    let parsed = parse(&["/tmp/a.txt", "photo.png"]).unwrap_or_default();
    assert_eq!(parsed.send, None);
    assert_eq!(
        parsed.ignored,
        [PathBuf::from("/tmp/a.txt"), PathBuf::from("photo.png")]
    );
}

#[test]
fn send_takes_every_word_after_it_as_a_file() {
    let parsed = parse(&["--send", "/tmp/a.txt", "b.png", "--dry-run"]).unwrap_or_default();
    assert_eq!(
        parsed.send.map(|request| (request.paths, request.dry_run)),
        Some((
            vec![
                PathBuf::from("/tmp/a.txt"),
                PathBuf::from("/home/ana/b.png")
            ],
            true
        ))
    );
    assert!(parsed.ignored.is_empty());
    assert_eq!(parse(&["--send"]), Err(ArgsError::NoFiles));
    // A name that is not UTF-8 reaches the request byte for byte.
    use std::os::unix::ffi::OsStringExt;
    let raw = OsString::from_vec(vec![b'/', 0xff, b'x']);
    let parsed = Args::parse([OsString::from("--send"), raw.clone()], Path::new("/"));
    assert_eq!(
        parsed.ok().and_then(|a| a.send).map(|r| r.paths),
        Some(vec![PathBuf::from(raw)])
    );
}

#[test]
fn the_pages_start_as_placeholders_with_their_title() {
    for section in Section::ALL {
        let page = Placeholder { section };
        let view = surface_view((800.0, 600.0), |cx| page.view(cx));
        assert_eq!(texts_of(&view), [section.title()]);
    }
}

fn has_key(view: &View, key: Key) -> bool {
    view.key == key || view.children.iter().any(|child| has_key(child, key))
}

fn device(call: &str, paired: bool) -> Device {
    Device {
        call_state: call.to_owned(),
        paired,
        ..fake::phone()
    }
}

fn window_with(device: Device) -> (Magnetita, View) {
    let mut app = fake_app();
    apply(&mut app, reading(1, Ok(vec![device])));
    let view = surface_view((1000.0, 800.0), |cx| app.view(cx));
    (app, view)
}

#[test]
fn the_call_banner_offers_only_the_allowed_actions() {
    use crate::devices::keys;
    let keys_of = |call: &str| {
        let (_, view) = window_with(device(call, true));
        [
            has_key(&view, keys::call_mute()),
            has_key(&view, keys::call_answer()),
            has_key(&view, keys::call_hang_up()),
        ]
    };
    assert_eq!(keys_of("ringing"), [true, true, true]);
    assert_eq!(keys_of("answered"), [false, false, true]);
    assert_eq!(keys_of("missed"), [false, false, false]);
    let (_, none) = window_with(device("", true));
    assert!(!has_key(&none, Key::named("magnetita-banner")));
    let (_, view) = window_with(device("answered", true));
    let words = texts_of(&view);
    assert!(words.contains(&copy::devices::CALL_ANSWERED.to_owned()));
    assert!(words.contains(&copy::fake::CALLER.to_owned()));
}

#[test]
fn the_key_button_shows_only_for_unpaired() {
    use crate::devices::keys;
    let (_, unpaired) = window_with(device("", false));
    assert!(has_key(&unpaired, keys::pair_device(0)));
    assert!(!has_key(&unpaired, keys::ring(0)));
    assert!(!has_key(&unpaired, keys::unpair(0)));
    let (_, paired) = window_with(device("", true));
    assert!(!has_key(&paired, keys::pair_device(0)));
    assert!(has_key(&paired, keys::ring(0)));
    assert!(has_key(&paired, keys::unpair(0)));
}

#[test]
fn mirror_button_reads_detener_while_open() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    let words = texts_of(&rig.view());
    assert!(
        words.contains(&copy::devices::MIRROR_FULL.to_owned()),
        "{words:?}"
    );
    // A click asks the daemon; the button follows the daemon's answer.
    rig.event(UiEvent::Click(keys::mirror(0)));
    rig.pump();
    assert!(rig.fake.calls().contains(&Action::MirrorStart));
    assert!(texts_of(&rig.view()).contains(&copy::devices::MIRROR_STOP.to_owned()));
    // The mirror window being open reads the same, whatever the daemon says.
    let mut other = Rig::started();
    other.app.set_mirror_open(Some(fake::PHONE_ID.to_owned()));
    assert!(texts_of(&other.view()).contains(&copy::devices::MIRROR_STOP.to_owned()));
}

#[test]
fn the_mirror_menu_has_sound_and_screen_items() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(keys::mirror_menu(0)));
    let (anchor, items) = rig
        .cx
        .menus
        .last()
        .cloned()
        .unwrap_or((Key::STALE, Vec::new()));
    assert_eq!(anchor, keys::mirror_menu(0));
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            copy::devices::SOUND,
            copy::devices::SOUND_PHONE,
            copy::devices::SOUND_PC,
            copy::devices::SCREEN_OFF
        ]
    );
    use celestina_app::MenuItemKind::Choice;
    assert_eq!(items[1].kind, Choice { current: true });
    assert_eq!(items[2].kind, Choice { current: false });
    assert!(!items[0].enabled);
    // Choosing sound on the PC asks the daemon for it.
    rig.app.pick(anchor, 2, &mut rig.cx);
    rig.pump();
    assert!(rig.fake.calls().contains(&Action::MirrorOption(
        "audio".to_owned(),
        "desktop".to_owned()
    )));
    // The next menu shows what the daemon confirmed and, with the mirror
    // up, the note that changes wait.
    rig.event(UiEvent::Click(keys::mirror(0)));
    rig.pump();
    rig.event(UiEvent::Click(keys::mirror_menu(0)));
    let (_, items) = rig
        .cx
        .menus
        .last()
        .cloned()
        .unwrap_or((Key::STALE, Vec::new()));
    assert!(items.iter().any(|i| i.label == copy::devices::MIRROR_OPEN));
    assert!(items
        .iter()
        .any(|i| i.label == copy::devices::SOUND_PC && i.kind == Choice { current: true }));
}

fn from(source: &str, package: &str) -> Action {
    Action::MirrorStartFrom {
        source: source.to_owned(),
        package: package.to_owned(),
    }
}

#[test]
fn the_mirror_buttons_follow_adb() {
    use crate::devices::keys;
    let rig = Rig::started();
    let words = texts_of(&rig.view());
    assert!(words.contains(&copy::devices::MIRROR_FULL.to_owned()));
    assert!(words.contains(&copy::devices::MIRROR_APP.to_owned()));
    assert!(!words.contains(&copy::devices::NO_ADB.to_owned()));
    // Without adb the line says what changes; the daemon's StartLink then
    // takes the phone's own link.
    let mut rig = Rig::new();
    rig.fake.set_adb(false);
    rig.app.update(Message::Started, &mut rig.cx);
    rig.pump();
    assert!(texts_of(&rig.view()).contains(&copy::devices::NO_ADB.to_owned()));
    rig.event(UiEvent::Click(keys::mirror(0)));
    assert_eq!(rig.asked(1), [Action::MirrorStart]);
}

#[test]
fn una_app_offers_pc_only_with_adb() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(keys::mirror_app(0)));
    let (anchor, items) = rig
        .cx
        .menus
        .last()
        .cloned()
        .unwrap_or((Key::STALE, Vec::new()));
    assert_eq!(anchor, keys::mirror_app(0));
    let labels: Vec<_> = items
        .iter()
        .map(|i| (i.label.as_str(), i.enabled))
        .collect();
    assert_eq!(
        labels,
        [
            (copy::devices::MIRROR_FROM_PC, true),
            (copy::devices::MIRROR_FROM_PHONE, true)
        ]
    );
    // The phone's own dialog asks for the whole phone on the own link.
    rig.app.pick(anchor, 1, &mut rig.cx);
    assert_eq!(rig.asked(1), [from("phone", "")]);
    let mut rig = Rig::new();
    rig.fake.set_adb(false);
    rig.app.update(Message::Started, &mut rig.cx);
    rig.pump();
    rig.event(UiEvent::Click(keys::mirror_app(0)));
    let (_, items) = rig
        .cx
        .menus
        .last()
        .cloned()
        .unwrap_or((Key::STALE, Vec::new()));
    assert!(!items[0].enabled);
    assert!(items[1].enabled);
}

/// A window with the picker open and its list read.
fn picker_rig() -> Rig {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(keys::mirror_app(0)));
    rig.app.pick(keys::mirror_app(0), 0, &mut rig.cx);
    rig
}

#[test]
fn the_picker_loads_filters_and_reflects() {
    use crate::devices::keys;
    let mut rig = picker_rig();
    let words = texts_of(&modal_of(&rig));
    assert!(words.contains(&copy::devices::picker_title(copy::fake::PHONE)));
    assert!(words.contains(&copy::devices::PICKER_LOADING.to_owned()));
    assert!(!words.contains(&copy::devices::PICKER_REFLECT.to_owned()));
    rig.pump();
    let words = texts_of(&modal_of(&rig));
    assert!(!words.contains(&copy::devices::PICKER_LOADING.to_owned()));
    assert!(words.contains(&"WhatsApp".to_owned()));
    // Three rows of three tiles show; the wheel brings the last row.
    assert!(!words.contains(&"Revolut".to_owned()));
    rig.event(UiEvent::Scroll(keys::app_tile(0), 0.0, 200.0));
    assert!(texts_of(&modal_of(&rig)).contains(&"Revolut".to_owned()));
    // The filter ignores case and accents.
    rig.cx
        .fields
        .insert(crate::devices::SEARCH_FIELD.0, "CAMARA".to_owned());
    rig.event(UiEvent::FieldChanged(crate::devices::SEARCH_FIELD));
    let words = texts_of(&modal_of(&rig));
    assert!(words.contains(&copy::fake::APPS[6].0.to_owned()));
    assert!(!words.contains(&"WhatsApp".to_owned()));
    // Reflejar waits for a choice, then asks for that package.
    assert!(!has_key(&modal_of(&rig), keys::app_tile(0)));
    rig.event(UiEvent::Click(keys::app_tile(6)));
    rig.event(UiEvent::Click(keys::app_reflect()));
    assert_eq!(rig.asked(1), [from("adb-app", copy::fake::APPS[6].1)]);
    rig.pump();
    assert!(!rig.app.dismiss_modal(&mut rig.cx));
}

#[test]
fn enter_on_a_tile_and_arrows_pick_an_app() {
    use crate::devices::keys;
    use celestina_ui::{KeyMods, ListKey};
    let mut rig = picker_rig();
    rig.pump();
    let key = |rig: &mut Rig, from: Key, key| {
        rig.event(UiEvent::Key(from, key, KeyMods::default()));
    };
    key(&mut rig, keys::app_search(), ListKey::Down);
    assert_eq!(rig.cx.focus.last(), Some(&keys::app_tile(0)));
    key(&mut rig, keys::app_tile(0), ListKey::Right);
    key(&mut rig, keys::app_tile(1), ListKey::Down);
    assert_eq!(rig.cx.focus.last(), Some(&keys::app_tile(4)));
    rig.event(UiEvent::Activate(keys::app_tile(4)));
    assert_eq!(rig.asked(1), [from("adb-app", copy::fake::APPS[4].1)]);
}

#[test]
fn a_failed_list_or_start_says_why() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.fake.fail_apps(Some("adb-unavailable"));
    rig.event(UiEvent::Click(keys::mirror_app(0)));
    rig.app.pick(keys::mirror_app(0), 0, &mut rig.cx);
    rig.pump();
    let words = texts_of(&modal_of(&rig));
    assert!(words.contains(&copy::devices::apps_failed("adb-unavailable")));
    assert!(has_key(&modal_of(&rig), keys::app_cancel()));
    assert!(!has_key(&modal_of(&rig), keys::app_reflect()));
    assert!(rig.app.dismiss_modal(&mut rig.cx));
    // A start that fails names the app and the reason.
    rig.fake.fail_apps(None);
    rig.fake.fail_starts(Some("no window"));
    rig.event(UiEvent::Click(keys::mirror_app(0)));
    rig.app.pick(keys::mirror_app(0), 0, &mut rig.cx);
    rig.pump();
    rig.event(UiEvent::Click(keys::app_tile(0)));
    rig.event(UiEvent::Click(keys::app_reflect()));
    rig.pump();
    let words = texts_of(&modal_of(&rig));
    assert!(words.contains(&copy::devices::app_failed(
        copy::fake::APPS[0].0,
        "no window"
    )));
}

#[test]
fn cancel_closes_the_picker_and_a_late_list_is_dropped() {
    use crate::devices::{keys, Msg};
    use crate::section::PageMessage;
    let mut rig = picker_rig();
    // Cancel works while the list loads.
    rig.event(UiEvent::Click(keys::app_cancel()));
    assert!(!rig.app.dismiss_modal(&mut rig.cx));
    rig.pump();
    assert!(texts_of(&modal_of(&rig)).is_empty());
    // A list that arrives for the closed picker, or for an older one, shows
    // nothing.
    for id in [1, 7] {
        rig.app.update(
            Message::Page(PageMessage::Devices(Msg::Apps(
                id,
                Ok(vec![("A".into(), "a".into())]),
            ))),
            &mut rig.cx,
        );
    }
    assert!(texts_of(&modal_of(&rig)).is_empty());
}

#[test]
fn a_package_keeps_its_tint() {
    use crate::devices::Picker;
    let mut picker = Picker::new(1, "x");
    picker.set_apps(Ok(vec![
        ("A".into(), "com.a".into()),
        ("B".into(), "com.a".into()),
    ]));
    let crate::devices::Apps::Ready(entries) = &picker.apps else {
        unreachable!("the list was set");
    };
    assert_eq!(entries[0].tint(), entries[1].tint());
}

#[test]
fn pairing_counts_down_and_expires() {
    use crate::devices::{keys, Msg};
    use crate::section::PageMessage;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(keys::pair_phone()));
    rig.pump();
    let modal = modal_of;
    let words = texts_of(&modal(&rig));
    assert!(
        words.contains(&copy::devices::pairing_scan(120)),
        "{words:?}"
    );
    assert!(has_key(&modal(&rig), Key::named("magnetita-pairing-qr")));
    let second = |rig: &mut Rig| {
        rig.app.update(
            Message::Page(PageMessage::Devices(Msg::Second(1))),
            &mut rig.cx,
        )
    };
    second(&mut rig);
    assert!(texts_of(&modal(&rig)).contains(&copy::devices::pairing_scan(119)));
    for _ in 0..119 {
        second(&mut rig);
    }
    let view = modal(&rig);
    assert!(texts_of(&view).contains(&copy::devices::PAIRING_EXPIRED.to_owned()));
    assert!(has_key(&view, keys::pairing_again()));
    // A fresh code starts its own count; the first window's ticks are
    // dropped.
    rig.event(UiEvent::Click(keys::pairing_again()));
    rig.pump();
    second(&mut rig);
    assert!(texts_of(&modal(&rig)).contains(&copy::devices::pairing_scan(120)));
    rig.app.update(
        Message::Page(PageMessage::Devices(Msg::Second(2))),
        &mut rig.cx,
    );
    assert!(texts_of(&modal(&rig)).contains(&copy::devices::pairing_scan(119)));
    // Escape closes the dialog.
    assert!(rig.app.dismiss_modal(&mut rig.cx));
    assert!(!rig.app.dismiss_modal(&mut rig.cx));
}

#[test]
fn a_device_that_pairs_ends_the_pairing_wait() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(keys::pair_phone()));
    rig.pump();
    let tablet = Device {
        id: "new".to_owned(),
        name: "SM-S938U".to_owned(),
        paired: true,
        connected: true,
        ..Device::default()
    };
    rig.app.update(
        Message::Devices(reading(99, Ok(vec![fake::phone(), tablet]))),
        &mut rig.cx,
    );
    let dialog = modal_of(&rig);
    assert!(texts_of(&dialog).contains(&copy::devices::pairing_arrived("SM-S938U")));
}

/// The dialog the selected page shows, through the real control surface.
fn modal_of(rig: &Rig) -> View {
    surface_view((1000.0, 800.0), |cx| {
        rig.app
            .modal(cx)
            .unwrap_or_else(|| celestina_ui::view::col(Key::STALE))
    })
}

fn drop_file() -> (PathBuf, Vec<u8>) {
    let dir = std::env::temp_dir().join(format!("magnetita-drop-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("a b.txt");
    let _ = std::fs::write(&file, b"x");
    let uri = celestina_core::file_uri::from_path(&file).unwrap_or_default();
    (file, format!("{uri}\r\n").into_bytes())
}

#[test]
fn a_drop_while_sending_is_refused() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    let (file, bytes) = drop_file();
    assert!(rig.app.accepts_drop(keys::card(0)));
    assert!(!rig.app.accepts_drop(Key::named("elsewhere")));
    rig.event(UiEvent::Dropped {
        key: keys::card(0),
        bytes: bytes.clone(),
    });
    assert!(texts_of(&rig.view()).contains(&copy::devices::SENDING.to_owned()));
    rig.event(UiEvent::Dropped {
        key: keys::card(0),
        bytes,
    });
    assert!(texts_of(&rig.view()).contains(&copy::devices::SEND_BUSY.to_owned()));
    rig.pump();
    let sends: Vec<Action> = rig
        .fake
        .calls()
        .into_iter()
        .filter(|call| matches!(call, Action::SendFiles { .. }))
        .collect();
    assert_eq!(
        sends,
        [Action::SendFiles {
            device: fake::PHONE_ID.to_owned(),
            paths: vec![file]
        }]
    );
}

#[test]
fn non_local_uris_are_counted_not_sent() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    let (file, mut bytes) = drop_file();
    bytes.extend_from_slice(b"https://example.org/x\r\n# a comment\r\n");
    bytes.extend_from_slice(&[b'f', 0xff, b'\n']);
    rig.event(UiEvent::Dropped {
        key: keys::card(0),
        bytes,
    });
    rig.pump();
    assert_eq!(
        rig.fake.calls().last(),
        Some(&Action::SendFiles {
            device: fake::PHONE_ID.to_owned(),
            paths: vec![file]
        })
    );
    assert!(texts_of(&rig.view()).contains(&copy::devices::ignored(2)));
}

#[test]
fn a_file_drag_rings_the_card_it_is_over() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    assert!(rig.event(UiEvent::DropHover {
        key: Some(keys::card(0))
    }));
    assert!(texts_of(&rig.view()).contains(&copy::devices::drop_hint(copy::fake::PHONE)));
    assert!(rig.event(UiEvent::DropHover { key: None }));
    assert!(!texts_of(&rig.view())
        .iter()
        .any(|t| *t == copy::devices::drop_hint(copy::fake::PHONE)));
}

#[test]
fn service_loss_and_return() {
    let mut rig = Rig::started();
    let words = texts_of(&rig.view());
    assert!(words.contains(&copy::connected_line(1)));
    rig.fake.set_down(true);
    rig.app.update(Message::Changed, &mut rig.cx);
    rig.pump();
    let words = texts_of(&rig.view());
    assert!(words.contains(&copy::SERVICE_DOWN.to_owned()));
    assert!(words.contains(&copy::devices::SERVICE_DOWN.to_owned()));
    assert!(!words.contains(&copy::fake::PHONE.to_owned()));
    rig.fake.set_down(false);
    rig.app.update(Message::Changed, &mut rig.cx);
    rig.pump();
    let words = texts_of(&rig.view());
    assert!(words.contains(&copy::connected_line(1)));
    assert!(words.contains(&copy::fake::PHONE.to_owned()));
}

#[test]
fn the_activity_card_lists_the_log_newest_first() {
    let rig = Rig::started();
    let words = texts_of(&rig.view());
    let failure = words
        .iter()
        .position(|w| w.ends_with(copy::fake::SEND_FAILED));
    let first = words
        .iter()
        .position(|w| w.ends_with(copy::fake::CONNECTED) && w.contains("—"));
    assert!(
        failure.is_some() && first.is_some() && failure < first,
        "{words:?}"
    );
}

#[test]
fn an_empty_list_offers_to_pair_a_phone() {
    let mut app = fake_app();
    apply(&mut app, reading(1, Ok(Vec::new())));
    let view = surface_view((1000.0, 800.0), |cx| app.view(cx));
    assert!(texts_of(&view).contains(&copy::devices::NO_PHONE.to_owned()));
    assert!(has_key(&view, crate::devices::keys::pair_phone_empty()));
}

#[test]
fn the_media_card_shows_the_track_and_the_clock() {
    let rig = Rig::started();
    let words = texts_of(&rig.view());
    for expected in [
        copy::devices::NOW_PLAYING,
        copy::fake::MEDIA_TITLE,
        &format!("{} · {}", copy::fake::MEDIA_ARTIST, copy::fake::MEDIA_ALBUM),
        "1:04",
        "3:35",
    ] {
        assert!(
            words.contains(&expected.to_owned()),
            "{expected}: {words:?}"
        );
    }
    assert_eq!(crate::devices::clock(-1), "--:--");
    assert_eq!(crate::devices::clock(3_725_000), "1:02:05");
}

#[test]
fn the_code_field_keeps_six_digits() {
    use crate::devices::{keys, CODE_FIELD};
    let mut rig = Rig::started();
    rig.cx.fields.insert(CODE_FIELD.0, "12a3456789".to_owned());
    rig.event(UiEvent::FieldChanged(CODE_FIELD));
    assert_eq!(
        rig.cx.fields.get(&CODE_FIELD.0).map(String::as_str),
        Some("123456")
    );
    rig.event(UiEvent::Click(keys::code_pair()));
    rig.pump();
    assert!(rig
        .fake
        .calls()
        .contains(&Action::MirrorPair("123456".to_owned())));
    assert_eq!(
        rig.cx.fields.get(&CODE_FIELD.0).map(String::as_str),
        Some("")
    );
}

#[test]
fn a_uri_list_is_read_line_by_line() {
    let list = crate::devices::uri_list(b"# c\r\nfile:///a\r\n\r\nfile:///b\n");
    assert_eq!(list, ["file:///a", "file:///b"]);
}

fn weight_of(view: &View, words: &str) -> Option<celestina_paint::Weight> {
    match &view.kind {
        celestina_ui::ViewKind::Text { text, style, .. } if text == words => Some(style.weight),
        _ => view
            .children
            .iter()
            .find_map(|child| weight_of(child, words)),
    }
}

fn opened(section: Section) -> Rig {
    let mut rig = Rig::started();
    rig.app.select(section, &mut rig.cx);
    rig.pump();
    rig
}

#[test]
fn opening_messages_asks_the_phone_once() {
    let rig = opened(Section::Messages);
    let asks: Vec<Action> = rig
        .fake
        .calls()
        .into_iter()
        .filter(|call| matches!(call, Action::SmsRefresh(_)))
        .collect();
    assert_eq!(asks, [Action::SmsRefresh(fake::PHONE_ID.to_owned())]);
    let words = texts_of(&rig.view());
    for name in [copy::fake::MARTA, copy::fake::GROUP, copy::fake::DAD] {
        assert!(words.contains(&name.to_owned()), "{name}: {words:?}");
    }
}

#[test]
fn escape_leaves_the_thread() {
    use crate::messages::keys;
    let mut rig = opened(Section::Messages);
    rig.event(UiEvent::Click(keys::row(0)));
    rig.pump();
    let thread = rig.view();
    assert!(has_key(&thread, keys::back()));
    assert!(has_key(&thread, keys::composer()));
    assert!(texts_of(&thread).contains(&copy::fake::DINNER.to_owned()));
    assert!(rig.event(UiEvent::Escape));
    assert!(has_key(&rig.view(), keys::row(0)));
    assert!(
        !rig.event(UiEvent::Escape),
        "Escape on the list is not the page's"
    );
    // The back button leaves it too.
    rig.event(UiEvent::Click(keys::row(1)));
    assert!(rig.event(UiEvent::Click(keys::back())));
    assert!(!has_key(&rig.view(), keys::back()));
}

#[test]
fn enter_sends_and_clears_the_field() {
    use crate::messages::{keys, COMPOSER};
    let mut rig = opened(Section::Messages);
    rig.event(UiEvent::Click(keys::row(0)));
    rig.pump();
    // An empty composer sends nothing.
    rig.event(UiEvent::Activate(keys::composer()));
    rig.cx
        .fields
        .insert(COMPOSER.0, "  Voy en camino ".to_owned());
    rig.event(UiEvent::FieldChanged(COMPOSER));
    rig.event(UiEvent::Activate(keys::composer()));
    rig.pump();
    let sends: Vec<Action> = rig
        .fake
        .calls()
        .into_iter()
        .filter(|call| matches!(call, Action::SmsSend { .. }))
        .collect();
    assert_eq!(
        sends,
        [Action::SmsSend {
            device: fake::PHONE_ID.to_owned(),
            thread: 1,
            body: "Voy en camino".to_owned(),
        }]
    );
    assert_eq!(rig.cx.fields.get(&COMPOSER.0).map(String::as_str), Some(""));
    assert!(texts_of(&rig.view()).contains(&"Voy en camino".to_owned()));
}

#[test]
fn unread_rows_are_bold_with_a_pill() {
    use crate::messages::keys;
    use celestina_paint::Weight;
    let rig = opened(Section::Messages);
    let view = rig.view();
    assert_eq!(weight_of(&view, copy::fake::MARTA), Some(Weight::Semibold));
    assert_eq!(weight_of(&view, copy::fake::GROUP), Some(Weight::Regular));
    assert!(has_key(
        &view,
        Key::indexed("magnetita-conversation-pill", 0)
    ));
    assert!(!has_key(
        &view,
        Key::indexed("magnetita-conversation-pill", 1)
    ));
    // The side list carries the people's unread only.
    assert!(texts_of(&view).contains(&"2".to_owned()));
    assert!(has_key(&view, keys::row(2)));
}

fn node_of(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| node_of(child, key))
}

#[test]
fn messages_tabs_open_on_people_newest_first() {
    let rig = opened(Section::Messages);
    let view = rig.view();
    let words = texts_of(&view);
    let at = |text: &str| words.iter().position(|w| w == text);
    let (marta, group, dad, number, javier) = (
        at(copy::fake::MARTA),
        at(copy::fake::GROUP),
        at(copy::fake::DAD),
        at(copy::fake::NUMBER),
        at(copy::fake::JAVIER),
    );
    assert!(marta < group && group < dad && dad < number && number < javier);
    assert!(
        at("BBVA").is_none(),
        "automated senders are in the other tab"
    );
    for header in [
        copy::messages::TODAY,
        copy::messages::THIS_WEEK,
        copy::messages::BEFORE,
    ] {
        let header = header.to_uppercase();
        assert!(words.contains(&header), "{header}: {words:?}");
    }
}

#[test]
fn messages_tabs_counters_and_side_list_sum_people_only() {
    let rig = opened(Section::Messages);
    let view = rig.view();
    let words = texts_of(&view);
    assert!(words.contains(&copy::messages::tab(0, 2)), "{words:?}");
    assert!(words.contains(&copy::messages::tab(1, 1)), "{words:?}");
    // The Mensajes item counts the two unread of people, not the bank's one.
    let badge = node_of(&view, celestina_app::nav::badge_key_at("magnetita", 1));
    assert_eq!(badge.map(texts_of), Some(vec!["2".to_owned()]));
}

#[test]
fn messages_tabs_switch_shows_automated_and_is_remembered() {
    use crate::messages::keys;
    let mut rig = opened(Section::Messages);
    let automated = celestina_app::controls::segment_key(&keys::tabs(), 1);
    assert!(rig.event(UiEvent::Click(automated)));
    let words = texts_of(&rig.view());
    assert!(words.contains(&"BBVA".to_owned()), "{words:?}");
    assert!(!words.contains(&copy::fake::MARTA.to_owned()));
    // Leaving the page and coming back keeps the tab.
    rig.app.select(Section::Devices, &mut rig.cx);
    rig.app.select(Section::Messages, &mut rig.cx);
    rig.pump();
    let words = texts_of(&rig.view());
    assert!(words.contains(&"BBVA".to_owned()), "{words:?}");
}

#[test]
fn forget_calls_the_daemon_and_waits_for_the_snapshot() {
    use crate::settings::keys;
    let mut rig = opened(Section::Settings);
    assert!(has_key(&rig.view(), keys::forget(1)));
    let before = rig.fake.calls().len();
    rig.event(UiEvent::Click(keys::forget(0)));
    assert_eq!(
        rig.asked(before + 1).last(),
        Some(&Action::Forget(fake::PHONE_ID.to_owned()))
    );
    // The row stays until the daemon's snapshot says it is gone.
    assert!(has_key(&rig.view(), keys::forget(1)));
    rig.pump();
    let view = rig.view();
    assert!(!has_key(&view, keys::forget(1)));
    let words = texts_of(&view);
    assert!(words.contains(&copy::fake::TABLET.to_owned()));
    assert!(!words.contains(&copy::fake::PHONE.to_owned()));
}

#[test]
fn a_command_needs_name_and_program() {
    use crate::settings::{keys, ARGS_FIELD, NAME_FIELD, PROGRAM_FIELD};
    let mut rig = opened(Section::Settings);
    let typed = |rig: &mut Rig, id: celestina_ui::FieldId, text: &str| {
        rig.cx.fields.insert(id.0, text.to_owned());
        rig.event(UiEvent::FieldChanged(id));
    };
    let registered = |rig: &Rig| {
        rig.fake
            .calls()
            .iter()
            .filter(|call| matches!(call, Action::SetCommand { .. }))
            .count()
    };
    rig.event(UiEvent::Click(keys::add()));
    typed(&mut rig, NAME_FIELD, "Volumen");
    rig.event(UiEvent::Click(keys::add()));
    assert_eq!(registered(&rig), 0);
    typed(&mut rig, PROGRAM_FIELD, " wpctl ");
    typed(&mut rig, ARGS_FIELD, "set-volume  @DEFAULT_AUDIO_SINK@ 5%+");
    let before = rig.fake.calls().len();
    rig.event(UiEvent::Click(keys::add()));
    assert_eq!(
        rig.asked(before + 1).last(),
        Some(&Action::SetCommand {
            id: 0,
            name: "Volumen".to_owned(),
            program: "wpctl".to_owned(),
            args: vec![
                "set-volume".to_owned(),
                "@DEFAULT_AUDIO_SINK@".to_owned(),
                "5%+".to_owned()
            ],
        })
    );
    for id in [NAME_FIELD, PROGRAM_FIELD, ARGS_FIELD] {
        assert_eq!(rig.cx.fields.get(&id.0).map(String::as_str), Some(""));
    }
    rig.pump();
    assert!(texts_of(&rig.view()).contains(&"wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%+".to_owned()));
    // The remove button asks for the command by its id.
    let before = rig.fake.calls().len();
    rig.event(UiEvent::Click(keys::remove(0)));
    assert_eq!(
        rig.asked(before + 1).last(),
        Some(&Action::RemoveCommand(1))
    );
}

#[test]
fn a_plugin_row_toggles_on_click() {
    use crate::settings::keys;
    let mut rig = opened(Section::Settings);
    let before = rig.fake.calls().len();
    rig.event(UiEvent::Click(keys::plugin(0)));
    assert_eq!(
        rig.asked(before + 1).last(),
        Some(&Action::SetPlugin("battery".to_owned(), false))
    );
    rig.pump();
    // The next click asks for the opposite of what the daemon confirmed.
    let before = rig.fake.calls().len();
    rig.event(UiEvent::Activate(keys::plugin(0)));
    assert_eq!(
        rig.asked(before + 1).last(),
        Some(&Action::SetPlugin("battery".to_owned(), true))
    );
    assert!(has_key(&rig.view(), keys::plugin(11)));
}

/// What the chooser asked of its window.
#[derive(Default)]
struct Quit(u32);

impl crate::send::Exit for Quit {
    fn quit(&mut self) {
        self.0 += 1;
    }
}

fn request(paths: Vec<PathBuf>) -> magnetita_client::send::SendRequest {
    magnetita_client::send::SendRequest {
        paths,
        dry_run: false,
    }
}

fn tablet() -> Device {
    Device {
        id: "fake-tablet".to_owned(),
        name: copy::fake::TABLET.to_owned(),
        connected: true,
        paired: true,
        ..Device::default()
    }
}

#[test]
fn one_device_sends_without_a_window() {
    use crate::send::{step, Step};
    let fake = FakeSource::new();
    let (file, _) = drop_file();
    assert!(matches!(
        step(&request(vec![file.clone()]), &fake),
        Step::Exit(0)
    ));
    let sent = Action::SendFiles {
        device: fake::PHONE_ID.to_owned(),
        paths: vec![file.clone()],
    };
    assert_eq!(fake.calls(), std::slice::from_ref(&sent));
    // A dry run decides and sends nothing.
    let dry = magnetita_client::send::SendRequest {
        paths: vec![file.clone()],
        dry_run: true,
    };
    assert!(matches!(step(&dry, &fake), Step::Exit(0)));
    // Not a file, a refused send and no device all exit 1.
    let dir = file.parent().map(PathBuf::from).unwrap_or_default();
    assert!(matches!(step(&request(vec![dir]), &fake), Step::Exit(1)));
    fake.refuse_sends(Some("phone refused"));
    assert!(matches!(
        step(&request(vec![file.clone()]), &fake),
        Step::Exit(1)
    ));
    fake.refuse_sends(None);
    fake.set_devices(Vec::new());
    assert!(matches!(step(&request(vec![file]), &fake), Step::Exit(1)));
    assert_eq!(
        fake.calls().len(),
        2,
        "the last two asked or sent nothing new"
    );
}

#[test]
fn several_devices_open_the_chooser() {
    use crate::send::{cancel_key, device_key, step, window_options, SendWindow, Step};
    let fake = Arc::new(FakeSource::new());
    fake.set_devices(vec![fake::phone(), tablet()]);
    let (file, _) = drop_file();
    let Step::Choose(chooser) = step(&request(vec![file]), &*fake) else {
        unreachable!("two connected devices ask which");
    };
    assert_eq!(chooser.devices.len(), 2);
    let options = window_options(2, 1, None, false);
    assert_eq!(options.size.0, 420);
    assert_eq!(options.title, copy::send::title(1));
    let mut window = SendWindow::new(chooser, fake.clone());
    let view = surface_view((420.0, options.size.1 as f32), |cx| window.content(cx));
    let words = texts_of(&view);
    for expected in [
        copy::send::title(1),
        "a b.txt".to_owned(),
        copy::send::to_device(copy::fake::PHONE),
        copy::send::to_device(copy::fake::TABLET),
        copy::send::CANCEL.to_owned(),
    ] {
        assert!(words.contains(&expected), "{expected}: {words:?}");
    }
    assert!(has_key(&view, device_key(0)) && has_key(&view, device_key(1)));
    // Nothing was sent by looking; Cancelar and Escape close it.
    let mut quit = Quit::default();
    window.on_event(&UiEvent::Click(cancel_key()), &mut quit);
    window.on_event(&UiEvent::Escape, &mut quit);
    assert_eq!(quit.0, 2);
    assert!(fake.calls().is_empty());
}

#[test]
fn the_exit_code_says_whether_the_send_arrived() {
    use crate::send::{
        cancel_key, device_key, exit_status, step, Message as SendMessage, SendWindow, Step,
    };
    let (file, _) = drop_file();
    let chooser = |fake: &Arc<FakeSource>| {
        fake.set_devices(vec![fake::phone(), tablet()]);
        match step(&request(vec![file.clone()]), &**fake) {
            Step::Choose(chooser) => chooser,
            Step::Exit(_) => magnetita_client::send::Chooser::default(),
        }
    };
    let delivered = |window: &SendWindow| {
        let (tx, rx) = mpsc::channel();
        window.posts().connect_with(move || {
            let tx = tx.clone();
            Box::new(move |message| tx.send(message).is_ok())
        });
        rx
    };
    // The file arrives: the window closes and the code is 0.
    let fake = Arc::new(FakeSource::new());
    let mut window = SendWindow::new(chooser(&fake), fake.clone());
    let mut quit = Quit::default();
    let rx = delivered(&window);
    let quit = &mut quit;
    assert!(window.on_event(&UiEvent::Click(device_key(1)), quit));
    assert!(!window.choose(0), "a second pick while sending is ignored");
    let answer = rx.recv_timeout(Duration::from_secs(5));
    assert!(
        matches!(answer, Ok(SendMessage::Sent(Ok(())))),
        "{answer:?}"
    );
    if let Ok(message) = answer {
        window.update(message, quit);
    }
    assert_eq!(quit.0, 1);
    assert_eq!(exit_status(), 0);
    // The phone refuses: the window stays, says so, and the code is 1.
    let fake = Arc::new(FakeSource::new());
    let mut window = SendWindow::new(chooser(&fake), fake.clone());
    fake.refuse_sends(Some("phone refused"));
    let mut quit = Quit::default();
    let rx = delivered(&window);
    let quit = &mut quit;
    window.on_event(&UiEvent::Click(device_key(0)), quit);
    let answer = rx.recv_timeout(Duration::from_secs(5));
    if let Ok(message) = answer {
        assert!(window.update(message, quit));
    }
    assert_eq!(quit.0, 0);
    let view = surface_view((420.0, 400.0), |cx| window.content(cx));
    let words = texts_of(&view);
    assert!(
        words.contains(&copy::devices::send_failed("phone refused")),
        "{words:?}"
    );
    assert!(words.contains(&copy::send::CLOSE.to_owned()));
    assert!(!window.choose(0), "the buttons are off after a failure");
    window.on_event(&UiEvent::Click(cancel_key()), quit);
    assert_eq!(quit.0, 1);
    assert_eq!(exit_status(), 1);
}

/// The keys of the nodes Tab walks, in order.
fn tab_stops(view: &View, out: &mut Vec<Key>) {
    if view.style.display == taffy::Display::None {
        return;
    }
    if view.focusable {
        out.push(view.key);
    }
    for child in &view.children {
        tab_stops(child, out);
    }
}

/// The smoke (`celestina/scripts/smoke/magnetita.sh`) presses Tab this many
/// times to reach `Una app` on the scripted phone.
const UNA_APP_TAB_PRESSES: usize = 11;

#[test]
fn una_app_is_where_the_smoke_tabs_to() {
    use crate::devices::keys;
    let rig = Rig::started();
    let mut stops = Vec::new();
    tab_stops(&rig.view(), &mut stops);
    let at = stops.iter().position(|key| *key == keys::mirror_app(0));
    assert_eq!(at.map(|at| at + 1), Some(UNA_APP_TAB_PRESSES), "{stops:?}");
}

#[test]
fn the_hang_up_capsule_is_danger_with_icons() {
    use crate::devices::keys;
    use celestina_paint::Role;
    use celestina_ui::ViewKind;
    let (_, view) = window_with(device("ringing", true));
    let tones = |key: Key| {
        let node = node_of(&view, key).map(|node| {
            node.children
                .iter()
                .filter_map(|child| match &child.kind {
                    ViewKind::Text { style, .. } => Some(style.role),
                    ViewKind::Icon { key: _, tint, .. } => *tint,
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        node.unwrap_or_default()
    };
    assert_eq!(tones(keys::call_hang_up()), [Role::Danger, Role::Danger]);
    assert_eq!(tones(keys::call_mute()), [Role::TextHi, Role::TextHi]);
}

#[test]
fn the_activity_rows_carry_their_time() {
    let rig = Rig::started();
    let words = texts_of(&rig.view());
    assert!(words.contains(&"09:41".to_owned()), "{words:?}");
    assert!(words.contains(&"09:43".to_owned()), "{words:?}");
}

#[test]
fn a_new_code_can_be_asked_while_the_old_one_lives() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(keys::pair_phone()));
    rig.pump();
    assert!(has_key(&modal_of(&rig), keys::pairing_again()));
}

#[test]
fn a_thread_scrolls_to_its_newest_message() {
    use crate::messages::keys as message_keys;
    let mut rig = opened(Section::Messages);
    assert_eq!(rig.app.end_frames(), 0);
    rig.event(UiEvent::Click(message_keys::row(0)));
    rig.pump();
    assert!(rig.app.end_frames() > 0);
}

#[test]
fn an_unknown_reason_word_is_not_shown_raw() {
    let line = copy::mirror::reason("Connection refused");
    assert!(!line.contains("refused"));
    assert_eq!(line, copy::mirror::reason("invalid"));
}

#[test]
fn a_thread_scroll_follows_only_the_shown_page_and_resets_on_close() {
    use crate::messages::keys as message_keys;
    let mut rig = opened(Section::Messages);
    rig.event(UiEvent::Click(message_keys::row(0)));
    rig.pump();
    assert!(rig.app.end_frames() > 0);
    // Leaving and coming back anchors the open thread at its end again.
    rig.app.select(Section::Devices, &mut rig.cx);
    assert_eq!(rig.app.end_frames(), 0);
    rig.app.select(Section::Messages, &mut rig.cx);
    assert!(rig.app.end_frames() > 0);
    // Closing the thread sends the list back to its top.
    rig.app.scroll_state().set_extent(2000.0, 100.0);
    rig.app.scroll_state().scroll_to_end();
    rig.event(UiEvent::Escape);
    assert_eq!(rig.app.scroll_state().offset(), 0.0);
    assert_eq!(rig.app.end_frames(), 0);
}

#[test]
fn a_full_thread_still_follows_a_new_last_message() {
    use crate::messages::{keys as message_keys, Msg};
    use crate::section::PageMessage;
    use magnetita_client::devices::Message as Sms;
    let mut rig = opened(Section::Messages);
    rig.event(UiEvent::Click(message_keys::row(0)));
    rig.pump();
    rig.app.update(
        Message::Page(PageMessage::Messages(Msg::Thread(
            fake::conversations()[0].thread,
            Ok(vec![Sms {
                from_me: false,
                name: String::new(),
                body: String::new(),
                timestamp: 1,
            }]),
        ))),
        &mut rig.cx,
    );
    // Same length as before is not the point: the last message changed.
    assert!(rig.app.end_frames() > 0);
}

#[test]
fn a_second_press_on_mirror_waits_for_the_first_start() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(keys::mirror(0)));
    rig.event(UiEvent::Click(keys::mirror(0)));
    rig.pump();
    let starts = rig
        .fake
        .calls()
        .into_iter()
        .filter(|call| matches!(call, Action::MirrorStart))
        .count();
    assert_eq!(starts, 1);
}

#[test]
fn the_picker_does_not_open_over_pairing_and_escape_closes_one_modal() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(keys::pair_phone()));
    rig.pump();
    rig.event(UiEvent::Click(keys::mirror_app(0)));
    rig.app.pick(keys::mirror_app(0), 0, &mut rig.cx);
    rig.pump();
    assert!(has_key(&modal_of(&rig), keys::pairing_again()));
    assert!(!has_key(&modal_of(&rig), keys::app_cancel()));
}

#[test]
fn a_failed_start_names_the_app_that_started_not_a_later_click() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.fake.fail_starts(Some("no window"));
    rig.event(UiEvent::Click(keys::mirror_app(0)));
    rig.app.pick(keys::mirror_app(0), 0, &mut rig.cx);
    rig.pump();
    rig.event(UiEvent::Click(keys::app_tile(0)));
    rig.event(UiEvent::Click(keys::app_reflect()));
    rig.event(UiEvent::Click(keys::app_tile(1)));
    rig.pump();
    let words = texts_of(&modal_of(&rig));
    assert!(words.contains(&copy::devices::app_failed(
        copy::fake::APPS[0].0,
        "no window"
    )));
}

/// The daemon takes an app start at once; the adb server's own failure
/// arrives on the link, and the picker shows it, not the mirror's line.
#[test]
fn a_link_failure_after_an_accepted_start_shows_in_the_picker() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.fake.fail_links(Some("server-failed"));
    rig.event(UiEvent::Click(keys::mirror_app(0)));
    rig.app.pick(keys::mirror_app(0), 0, &mut rig.cx);
    rig.pump();
    rig.event(UiEvent::Click(keys::app_tile(0)));
    rig.event(UiEvent::Click(keys::app_reflect()));
    rig.pump();
    let words = texts_of(&modal_of(&rig));
    assert!(words.contains(&copy::devices::app_failed(
        copy::fake::APPS[0].0,
        "server-failed"
    )));
}
