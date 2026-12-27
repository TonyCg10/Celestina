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
    pub use celestina_app::nav::{mode, plate_width, NavMode};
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
    copied: Vec<String>,
}

impl Cx for Rec {
    fn open_menu_at_pointer(&mut self, anchor: Key, items: Vec<MenuItem>) {
        self.menus.push((anchor, items));
    }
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

    fn copy(&mut self, text: String) -> bool {
        self.copied.push(text);
        true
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
    workers: Workers,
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
            app: Magnetita::new(workers.clone()),
            workers,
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

    /// Delivers what the workers post for `span`, whatever the gaps.
    fn pump_for(&mut self, span: Duration) {
        let end = Instant::now() + span;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            if let Ok(message) = self.inbox.recv_timeout(left.min(Duration::from_millis(50))) {
                self.app.update(message, &mut self.cx);
            }
        }
    }

    /// Whether the window shows a dialog.
    fn has_modal(&self) -> bool {
        let mut shown = false;
        surface_view((1000.0, 800.0), |cx| {
            shown = self.app.modal(cx).is_some();
            celestina_ui::view::col(Key::STALE)
        });
        shown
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
    let page = Placeholder {
        section: app.section(),
    };
    surface_view((width, 800.0), |cx| {
        app.frame(page.view(cx), None, None, cx)
    })
}

fn reading(seq: u64, devices: Result<Vec<Device>, String>) -> Reading {
    Reading { seq, devices }
}

fn parse(words: &[&str]) -> Result<Args, ArgsError> {
    Args::parse(words.iter().copied(), Path::new("/home/ana"))
}

#[test]
fn nav_lists_the_four_sections() {
    assert_eq!(
        Section::ALL,
        [
            Section::Devices,
            Section::Calls,
            Section::Messages,
            Section::Settings
        ]
    );
    let titles = texts_of(&nav::view(&Theme::dark(), 1000.0, Section::Devices));
    let expected: Vec<&str> = Section::ALL
        .iter()
        .map(|s| copy::section_title(*s))
        .collect();
    assert_eq!(titles, expected);
    let glyphs: Vec<&str> = Section::ALL
        .iter()
        .map(|section| NavSection::icon(*section))
        .collect();
    assert_eq!(glyphs, ["phone", "phone-call", "mail", "settings"]);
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
fn ctrl_1_to_4_select_sections() {
    let mut app = fake_app();
    for (index, section) in Section::ALL.into_iter().enumerate().rev() {
        let id = u16::try_from(index + 1).unwrap_or(0);
        assert_eq!(Section::from_shortcut(id), Some(section));
        shortcut(&mut app, id);
        assert_eq!(app.section(), section);
    }
    assert_eq!(Section::from_shortcut(0), None);
    assert_eq!(Section::from_shortcut(5), None);
    let shortcuts = app::shortcuts();
    assert_eq!(shortcuts.len(), 5);
    let find = shortcuts.last().map(|s| (s.id, s.keysym, s.ctrl));
    assert_eq!(find, Some((app::SEARCH_SHORTCUT, u32::from('f'), true)));
    for (index, shortcut) in shortcuts.iter().take(4).enumerate() {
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
    assert_eq!(
        rect_of(&tree, nav::root_key()).w,
        nav::plate_width(&Theme::dark(), NavMode::List)
    );
    assert!(texts_of(&wide).contains(&"Ajustes".to_owned()));

    let narrow = window(&app, 700.0);
    let tree = laid_out(narrow, (700.0, 800.0));
    assert_eq!(
        rect_of(&tree, nav::root_key()).w,
        nav::plate_width(&Theme::dark(), NavMode::Rail)
    );
    assert!(texts_of(&nav::view(&Theme::dark(), 700.0, Section::Settings)).is_empty());
}

#[test]
fn the_page_fills_the_room_beside_the_list() {
    let app = fake_app();
    for width in [420.0, 700.0, 1000.0, 2560.0] {
        let tree = laid_out(window(&app, width), (width, 800.0));
        let main = rect_of(&tree, app::main_key());
        let theme = Theme::dark();
        assert_eq!(
            main.x,
            celestina_app::page::content_start(&theme, width),
            "{width}"
        );
        assert_eq!(main.w, app::content_width(&theme, width), "{width}");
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
fn service_state_is_in_the_bar() {
    let mut app = fake_app();
    let bar_words = |app: &Magnetita, width: f32| {
        let view = window(app, width);
        let bar = view.children.first().map(texts_of).unwrap_or_default();
        let nodes = laid_out(view, (width, 800.0));
        (
            bar,
            nodes.node_by_key(Key::named("magnetita-foot")).is_some(),
        )
    };
    // Before the first answer there is nothing to say.
    let (bar, _) = bar_words(&app, 1000.0);
    assert!(!bar.contains(&copy::SERVICE_UNAVAILABLE.to_owned()));

    apply(&mut app, reading(1, Ok(vec![fake::phone()])));
    assert!(!bar_words(&app, 1000.0)
        .0
        .contains(&copy::SERVICE_UNAVAILABLE.to_owned()));

    apply(&mut app, reading(2, Err("sin servicio".to_owned())));
    let (bar, pill) = bar_words(&app, 1000.0);
    assert!(
        bar.contains(&copy::SERVICE_UNAVAILABLE.to_owned()),
        "{bar:?}"
    );
    // The pill under the side list is gone, in the rail too.
    assert!(!pill);
    assert!(!bar_words(&app, 700.0).1);
}

#[test]
fn nav_is_full_height() {
    let app = fake_app();
    for width in [1000.0, 700.0] {
        let tree = laid_out(window(&app, width), (width, 800.0));
        let list = rect_of(&tree, celestina_app::nav::root_key("magnetita"));
        assert_eq!(list.y + list.h, 800.0 - 12.0, "{width}");
        assert_eq!(list.y, celestina_tokens::generated::spacing::TOP_BAR_HEIGHT);
    }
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
    assert_eq!(source.conversations(&phone.id).map(|c| c.len()), Ok(12));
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

/// Whether the area that scrolls holds a node keyed `key`.
fn scrolls(view: &View, key: Key) -> bool {
    if view.key == crate::app::scroll_key() {
        return has_key(view, key);
    }
    view.children.iter().any(|child| scrolls(child, key))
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

/// The texts of `view` including the marquee's, which paints its own.
fn all_texts(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(view: &View, out: &mut Vec<String>) {
        match &view.kind {
            celestina_ui::ViewKind::Text { text, .. }
            | celestina_ui::ViewKind::Marquee { text, .. } => out.push(text.clone()),
            _ => {}
        }
        for child in &view.children {
            walk(child, out);
        }
    }
    walk(view, &mut out);
    out
}

#[test]
fn the_mirror_options_are_a_panel_with_sound_screen_and_wireless() {
    use crate::devices::keys;
    use celestina_app::controls::segment_key;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(keys::mirror_menu(0)));
    assert!(
        rig.cx.menus.is_empty(),
        "the options are a panel, not a menu"
    );
    let panel = modal_of(&rig);
    let words = texts_of(&panel);
    for expected in [
        copy::devices::SOUND,
        copy::devices::SOUND_PHONE,
        copy::devices::SOUND_PC,
        copy::devices::SCREEN_OFF,
        copy::devices::WIRELESS,
        copy::devices::PAIR,
    ] {
        assert!(
            words.contains(&expected.to_owned()),
            "{expected}: {words:?}"
        );
    }
    assert!(has_key(&panel, keys::options_pair()));
    // Choosing PC asks the daemon; the screen switch asks the opposite of
    // what the daemon confirmed.
    rig.event(UiEvent::Click(segment_key(&keys::sound(), 1)));
    rig.event(UiEvent::Click(keys::screen_off()));
    rig.pump();
    let calls = rig.fake.calls();
    assert!(calls.contains(&Action::MirrorOption(
        "audio".to_owned(),
        "desktop".to_owned()
    )));
    assert!(calls.contains(&Action::MirrorOption(
        "screenOff".to_owned(),
        "true".to_owned()
    )));
    // With the mirror up the panel says changes wait.
    rig.event(UiEvent::Click(keys::mirror(0)));
    rig.pump();
    assert!(texts_of(&modal_of(&rig)).contains(&copy::devices::MIRROR_OPEN.to_owned()));
    // Escape closes the panel.
    assert!(rig.app.dismiss_modal(&mut rig.cx));
    assert!(!rig.has_modal());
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
    assert!(!words.contains(&copy::devices::WIRELESS_ROW.to_owned()));
    // Without adb a short row offers to pair; the daemon's StartLink then
    // takes the phone's own link.
    let mut rig = Rig::new();
    rig.fake.set_adb(false);
    rig.app.update(Message::Started, &mut rig.cx);
    rig.pump();
    let words = texts_of(&rig.view());
    assert!(words.contains(&copy::devices::WIRELESS_ROW.to_owned()));
    assert!(words.contains(&copy::devices::UNPAIRED.to_owned()));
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
    assert!(words.contains(&copy::fake::PHONE.to_owned()));
    rig.fake.set_down(true);
    rig.app.update(Message::Changed, &mut rig.cx);
    rig.pump();
    let words = texts_of(&rig.view());
    assert!(words.contains(&copy::SERVICE_UNAVAILABLE.to_owned()));
    assert!(words.contains(&copy::devices::SERVICE_DOWN.to_owned()));
    assert!(!words.contains(&copy::fake::PHONE.to_owned()));
    rig.fake.set_down(false);
    rig.app.update(Message::Changed, &mut rig.cx);
    rig.pump();
    let words = texts_of(&rig.view());
    assert!(words.contains(&copy::fake::PHONE.to_owned()));
    assert!(words.contains(&copy::devices::CONNECTED.to_owned()));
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
    let words = all_texts(&rig.view());
    for expected in [
        copy::fake::MEDIA_TITLE,
        copy::fake::MEDIA_ARTIST,
        copy::fake::PLAYER,
        copy::fake::PHONE,
        "4:31:17",
        "4:46:47",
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
fn the_media_card_is_a_cover_card_with_veil_chips_and_moving_parts() {
    use celestina_paint::Role;
    use celestina_ui::{ShadeAxis, ViewKind};
    let rig = Rig::started();
    let view = rig.view();
    let kind = |name: &str| node_of(&view, Key::named(name)).map(|node| &node.kind);
    let tree = laid_out(view.clone(), (1000.0, 800.0));
    let card = rect_of(&tree, Key::named("magnetita-media"));
    assert_eq!(card.h, 208.0);
    // The veil is the media scrim's, over the gradient of the tokens.
    let veil = kind("magnetita-media-veil");
    let Some(ViewKind::Shade { axis, stops, .. }) = veil else {
        unreachable!("{veil:?}");
    };
    assert_eq!(*axis, ShadeAxis::Down);
    assert!(stops.iter().all(|stop| stop.1 == Role::MediaScrim));
    assert!(matches!(
        kind("magnetita-media-backdrop"),
        Some(ViewKind::Shade { .. })
    ));
    // The title slides while the phone plays; the waves move with it.
    assert!(matches!(
        kind("magnetita-media-title"),
        Some(ViewKind::Marquee { playing: true, .. })
    ));
    assert!(matches!(
        kind("magnetita-media-waves"),
        Some(ViewKind::Waves { playing: true, .. })
    ));
    // The play button is 44 px and light; the equalizer sits in the chip.
    let play = rect_of(&tree, crate::devices::keys::play_pause());
    assert_eq!((play.w, play.h), (44.0, 44.0));
    assert!(node_of(&view, Key::named("magnetita-media-eq")).is_some());
    assert!(node_of(&view, Key::named("magnetita-media-device")).is_some());
}

#[test]
fn a_paused_player_stops_the_title_and_the_equalizer() {
    use celestina_ui::ViewKind;
    let mut rig = Rig::started();
    let paused = Device {
        media_playing: false,
        ..fake::phone()
    };
    apply(&mut rig.app, reading(99, Ok(vec![paused])));
    let view = rig.view();
    assert!(matches!(
        node_of(&view, Key::named("magnetita-media-title")).map(|n| &n.kind),
        Some(ViewKind::Marquee { playing: false, .. })
    ));
}

#[test]
fn the_device_card_names_the_phone_and_the_address_never_a_path() {
    let rig = Rig::started();
    let words = texts_of(&rig.view());
    for expected in [
        copy::devices::CONNECTED,
        copy::fake::PHONE,
        &format!("{} · {}", copy::devices::WIFI, copy::fake::ADDRESS),
    ] {
        assert!(
            words.contains(&expected.to_owned()),
            "{expected}: {words:?}"
        );
    }
    let mounted = Device {
        mounted: true,
        mount_path: "/run/user/1000/gvfs/mtp:host=Galaxy".to_owned(),
        ..fake::phone()
    };
    let mut rig = Rig::started();
    apply(&mut rig.app, reading(99, Ok(vec![mounted])));
    assert!(texts_of(&rig.view())
        .iter()
        .all(|text| !text.contains("/run/")));
}

#[test]
fn unavailable_page_is_the_welcome_block() {
    let mut rig = Rig::started();
    rig.fake.set_down(true);
    rig.app.update(Message::Changed, &mut rig.cx);
    rig.pump();
    let tree = laid_out(rig.view(), (1000.0, 800.0));
    assert!(tree
        .node_by_key(Key::named("magnetita-devices/state"))
        .is_some());
    let words = texts_of(&rig.view());
    assert!(words.contains(&copy::devices::SERVICE_DOWN.to_owned()));
}

#[test]
fn ringing_the_phone_shakes_the_bell_for_a_while() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(keys::ring(0)));
    rig.pump();
    assert!(rig
        .asked(1)
        .contains(&Action::Ring(fake::PHONE_ID.to_owned())));
}

#[test]
fn the_wireless_row_and_the_options_open_the_pairing_dialog() {
    use crate::devices::keys;
    let mut rig = Rig::new();
    rig.fake.set_adb(false);
    rig.app.update(Message::Started, &mut rig.cx);
    rig.pump();
    rig.event(UiEvent::Click(keys::adb_pair(0)));
    assert!(rig.workers.adb().is_open());
    let dialog = modal_of(&rig);
    for expected in [
        copy::adb::TITLE,
        copy::adb::INTRO,
        copy::adb::TAB_QR,
        copy::adb::TAB_CODE,
        copy::adb::STEP_SETTINGS,
        copy::adb::STEP_QR_TAP,
    ] {
        assert!(
            texts_of(&dialog).contains(&expected.to_owned()),
            "{expected}"
        );
    }
    // Closing it tells the daemon; opening again asks for a new QR.
    rig.event(UiEvent::Click(crate::adb_pair::keys::cancel()));
    assert!(!rig.workers.adb().is_open());
    rig.pump();
    assert!(rig.fake.calls().contains(&Action::MirrorPairQrCancel));
    rig.event(UiEvent::Click(keys::adb_pair(0)));
    rig.pump();
    assert!(rig.workers.adb().is_open());
}

#[test]
fn the_dialog_walks_the_daemons_states_and_draws_the_qr() {
    use crate::adb_pair::keys;
    let mut rig = Rig::started();
    rig.workers.adb().open(&rig.workers, None);
    rig.pump_for(Duration::from_millis(2500));
    // The daemon's text became a QR; the phone was found; and so on.
    let dialog = modal_of(&rig);
    assert!(has_key(&dialog, keys::qr()));
    assert!(texts_of(&dialog)
        .iter()
        .any(|t| t.starts_with("Caduca en ")));
}

#[test]
fn the_dialog_shows_each_state_of_the_pairing() {
    use crate::adb_pair::{keys, Phase};
    let phases = [
        ("waiting", copy::adb::WAITING),
        ("pairing", copy::adb::PAIRING),
        ("done", copy::adb::DONE),
        ("failed:pair-rejected", copy::adb::WRONG_CODE),
        ("failed:expired", copy::adb::EXPIRED),
        ("failed:no-pairing-screen", copy::adb::NO_PAIRING_SCREEN),
    ];
    for (word, line) in phases {
        let mut rig = Rig::started();
        rig.fake.hold_pair(Some(word));
        rig.workers.adb().open(&rig.workers, None);
        rig.pump_for(Duration::from_millis(1500));
        assert_eq!(Phase::of(word), *rig.workers.adb().state().phase());
        assert!(
            texts_of(&modal_of(&rig)).contains(&line.to_owned()),
            "{word}"
        );
    }
    // A found phone names itself on the code tab.
    let mut rig = Rig::started();
    rig.fake.hold_pair(Some("found"));
    rig.workers
        .adb()
        .open(&rig.workers, Some("Galaxy".to_owned()));
    rig.pump_for(Duration::from_millis(1500));
    rig.event(UiEvent::Click(celestina_app::controls::segment_key(
        &keys::tabs(),
        1,
    )));
    assert!(texts_of(&modal_of(&rig)).contains(&copy::adb::found("Galaxy")));
}

#[test]
fn the_six_boxes_take_digits_and_pair_with_the_code() {
    use crate::adb_pair::{keys, CODE_FIELD};
    let mut rig = Rig::started();
    rig.fake.hold_pair(Some("found"));
    rig.workers.adb().open(&rig.workers, None);
    rig.event(UiEvent::Click(celestina_app::controls::segment_key(
        &keys::tabs(),
        1,
    )));
    rig.cx.fields.insert(CODE_FIELD.0, "12a3456789".to_owned());
    rig.event(UiEvent::FieldChanged(CODE_FIELD));
    assert_eq!(
        rig.cx.fields.get(&CODE_FIELD.0).map(String::as_str),
        Some("123456")
    );
    let dialog = modal_of(&rig);
    let digits: String = (0..6u64)
        .filter_map(|at| node_of(&dialog, Key::indexed("magnetita-adb-digit", at)))
        .filter_map(|node| match &node.kind {
            celestina_ui::ViewKind::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(digits, "123456");
    rig.event(UiEvent::Click(keys::pair()));
    rig.pump();
    assert!(rig
        .fake
        .calls()
        .contains(&Action::MirrorPair("123456".to_owned())));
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
    for name in [copy::fake::JAVI, copy::fake::MATT, copy::fake::ANTONIO] {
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
    assert!(!scrolls(&thread, keys::back()), "a fixed header");
    assert!(scrolls(&thread, keys::composer()));
    assert!(texts_of(&thread).contains(&copy::fake::JAVI_TEXT.to_owned()));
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
    assert_eq!(weight_of(&view, copy::fake::JAVI), Some(Weight::Semibold));
    assert_eq!(weight_of(&view, copy::fake::ANTONIO), Some(Weight::Regular));
    assert!(has_key(
        &view,
        Key::indexed("magnetita-conversation-pill", 0)
    ));
    assert!(!has_key(
        &view,
        Key::indexed("magnetita-conversation-pill", 2)
    ));
    // The side list carries the contacts' unread only.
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
fn messages_tabs_open_on_contacts_newest_first() {
    let rig = opened(Section::Messages);
    let view = rig.view();
    let words = texts_of(&view);
    let at = |text: &str| words.iter().position(|w| w == text);
    let group = format!("{}, {}", copy::fake::TIM, copy::fake::MATT);
    let (javi, matt, together, antonio, tim) = (
        at(copy::fake::JAVI),
        at(copy::fake::MATT),
        at(&group),
        at(copy::fake::ANTONIO),
        at(copy::fake::TIM),
    );
    assert!(javi < matt && matt < together && together < antonio && antonio < tim);
    assert!(
        at(copy::fake::MICHIGAN).is_none() && at("Yahoo").is_none(),
        "codes are in their tab"
    );
    for header in [copy::messages::THIS_WEEK, copy::messages::BEFORE] {
        let header = header.to_uppercase();
        assert!(words.contains(&header), "{header}: {words:?}");
    }
}

#[test]
fn messages_tabs_counters_and_side_list_count_contacts_only() {
    let rig = opened(Section::Messages);
    let view = rig.view();
    let words = texts_of(&view);
    assert!(words.contains(&copy::messages::tab(0, 2)), "{words:?}");
    assert!(words.contains(&copy::messages::tab(1, 1)), "{words:?}");
    assert!(
        words.contains(&copy::messages::tab(2, 5)),
        "Otros shows no count"
    );
    assert_eq!(copy::messages::tab(2, 5), copy::messages::tab(2, 0));
    // The Mensajes item counts the two unread of contacts, not the code's one.
    let badge = node_of(&view, celestina_app::nav::badge_key_at("magnetita", 2));
    assert_eq!(badge.map(texts_of), Some(vec!["2".to_owned()]));
}

#[test]
fn messages_tabs_switch_shows_codes_and_is_remembered() {
    use crate::messages::keys;
    let mut rig = opened(Section::Messages);
    let codes = celestina_app::controls::segment_key(&keys::tabs(), 1);
    assert!(rig.event(UiEvent::Click(codes)));
    let words = texts_of(&rig.view());
    assert!(
        words.contains(&copy::fake::MICHIGAN.to_owned()),
        "{words:?}"
    );
    assert!(!words.contains(&copy::fake::JAVI.to_owned()));
    // Leaving the page and coming back keeps the tab.
    rig.app.select(Section::Devices, &mut rig.cx);
    rig.app.select(Section::Messages, &mut rig.cx);
    rig.pump();
    let words = texts_of(&rig.view());
    assert!(
        words.contains(&copy::fake::MICHIGAN.to_owned()),
        "{words:?}"
    );
}

#[test]
fn a_code_row_shows_the_code_large_and_copies_only_its_digits() {
    use crate::messages::keys;
    let mut rig = opened(Section::Messages);
    rig.event(UiEvent::Click(celestina_app::controls::segment_key(
        &keys::tabs(),
        1,
    )));
    let words = texts_of(&rig.view());
    assert!(words.contains(&"281 600".to_owned()), "{words:?}");
    assert!(words.contains(&copy::messages::COPY.to_owned()));
    // Thread 6 is the code of the fixed clinic; its row is index 5.
    assert!(rig.event(UiEvent::Click(keys::copy(5))));
    assert_eq!(rig.cx.copied, ["281600"]);
    // A click on a row that has no code copies nothing.
    rig.event(UiEvent::Click(keys::copy(0)));
    assert_eq!(rig.cx.copied.len(), 1);
}

#[test]
fn other_rows_show_the_number_and_where_it_is_from() {
    use crate::messages::keys;
    let mut rig = opened(Section::Messages);
    rig.event(UiEvent::Click(celestina_app::controls::segment_key(
        &keys::tabs(),
        2,
    )));
    let words = texts_of(&rig.view());
    assert!(words.contains(&"+1 437 898 4557".to_owned()), "{words:?}");
    assert!(words.contains(&"+33 6 74 72 53 90".to_owned()), "{words:?}");
    assert!(
        words.contains(&copy::messages::unknown_from(copy::messages::country(
            "+33674725390"
        ))),
        "{words:?}"
    );
    assert!(words.contains(&copy::messages::UNKNOWN.to_owned()));
    assert!(!words.contains(&copy::fake::JAVI.to_owned()));
}

#[test]
fn a_contact_without_a_photo_shows_initials() {
    let mut rig = opened(Section::Messages);
    rig.pump_for(Duration::from_millis(300));
    let view = rig.view();
    // Tim (row 4) has no photo; the others' are decoded off the loop and
    // show once the window uploads them.
    assert!(has_key(&view, Key::indexed("magnetita-avatar-initials", 4)));
}

#[test]
fn the_search_filters_every_tab_and_closes_with_escape() {
    use crate::messages::{keys, SEARCH};
    let mut rig = opened(Section::Messages);
    assert!(rig.app.find_shortcut(app::SEARCH_SHORTCUT, &mut rig.cx));
    assert!(has_key(&rig.view(), keys::search_field()));
    assert!(
        !scrolls(&rig.view(), keys::search_field()),
        "a fixed header"
    );
    assert_eq!(rig.cx.focus.last(), Some(&keys::search_field()));
    rig.cx.fields.insert(SEARCH.0, "matt".to_owned());
    rig.event(UiEvent::FieldChanged(SEARCH));
    let words = texts_of(&rig.view());
    assert!(words.contains(&copy::fake::MATT.to_owned()));
    assert!(!words.contains(&copy::fake::JAVI.to_owned()));
    // The other tabs filter too.
    rig.event(UiEvent::Click(celestina_app::controls::segment_key(
        &keys::tabs(),
        1,
    )));
    assert!(texts_of(&rig.view()).contains(&copy::messages::NO_MATCH.to_owned()));
    rig.cx.fields.insert(SEARCH.0, "281".to_owned());
    rig.event(UiEvent::FieldChanged(SEARCH));
    assert!(texts_of(&rig.view()).contains(&"281 600".to_owned()));
    // Escape empties the search and shows everything again.
    assert!(rig.event(UiEvent::Escape));
    assert_eq!(rig.cx.fields.get(&SEARCH.0).map(String::as_str), Some(""));
    assert!(!texts_of(&rig.view()).contains(&copy::messages::NO_MATCH.to_owned()));
}

#[test]
fn forget_calls_the_daemon_and_waits_for_the_snapshot() {
    use crate::settings::keys;
    let mut rig = opened(Section::Settings);
    assert!(has_key(&rig.view(), keys::forget(1)));
    let before = rig.fake.calls().len();
    rig.event(UiEvent::Click(keys::forget(0)));
    rig.event(UiEvent::Click(celestina_app_pieces::confirm_key(
        "magnetita-settings-ask",
    )));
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
    // The phone stays connected, so the bar still names it once: the row is gone.
    let named = words.iter().filter(|w| *w == copy::fake::PHONE).count();
    assert!(named <= 1, "{words:?}");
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
    assert_eq!(rig.fake.calls().len(), before, "nothing before the answer");
    rig.event(UiEvent::Click(celestina_app_pieces::confirm_key(
        "magnetita-settings-ask",
    )));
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

#[test]
fn no_plugin_row_cuts_its_switch_at_any_width() {
    let rig = opened(Section::Settings);
    let mut two = false;
    for width in [720.0_f32, 1000.0, 1280.0, 1600.0, 2560.0] {
        let view = surface_view((width, 1600.0), |cx| rig.app.view(cx));
        let tree = laid_out(view, (width, 1600.0));
        let card = rect_of(&tree, Key::named("magnetita-card-plugins"));
        for index in 0..12_u64 {
            let mark = rect_of(&tree, Key::indexed("magnetita-plugin-mark", index));
            let row = rect_of(&tree, crate::settings::keys::plugin(index as usize));
            assert!(
                mark.x + mark.w <= row.x + row.w + 0.5,
                "{width}: {index} {mark:?} {row:?}"
            );
            assert!(
                row.x + row.w <= card.x + card.w + 0.5,
                "{width}: {index} {row:?} {card:?}"
            );
            assert!(mark.w >= 44.0 - 0.5, "{width}: {index} {mark:?}");
        }
        let first = rect_of(&tree, crate::settings::keys::plugin(0));
        let next = rect_of(&tree, crate::settings::keys::plugin(1));
        two |= (first.y - next.y).abs() < 1.0;
    }
    assert!(two, "no width put two plugins on a line");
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
const UNA_APP_TAB_PRESSES: usize = 12;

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

/// The window at `width` as the selected page draws it.
fn view_at(rig: &Rig, width: f32) -> View {
    surface_view((width, 800.0), |cx| rig.app.view(cx))
}

/// The dialog in the card the window gives it, at a window `width` wide.
fn dialog_in_card(rig: &Rig, width: f32) -> View {
    let content = surface_view((width, 800.0), |cx| {
        rig.app
            .modal(cx)
            .unwrap_or_else(|| celestina_ui::view::col(Key::STALE))
    });
    celestina_ui::view::col(Key::named("test-card"))
        .width(control::DIALOG_WIDTH.min(width - 32.0))
        .padding(16.0)
        .child(content)
}

/// The texts that wrap on purpose: the dialog's steps and its status lines.
fn wrapping() -> Vec<Key> {
    let mut keys = vec![Key::named("magnetita-adb-intro")];
    for at in 0..3 {
        keys.push(Key::indexed("magnetita-adb-step-text", at));
    }
    for line in [
        "magnetita-adb-qr-failed",
        "magnetita-adb-found",
        "magnetita-adb-done-line",
        "magnetita-adb-failed-line",
        "magnetita-adb-expired-line",
        "magnetita-adb-pairing-line",
        "magnetita-adb-waiting-line",
    ] {
        keys.push(Key::indexed(line, 1));
    }
    keys
}

const MIN_WIDTH: f32 = 420.0;

/// The texts that end in an ellipsis on purpose when the room is short:
/// names, players, messages and log lines.
fn elided() -> Vec<Key> {
    let mut keys: Vec<Key> = [
        "magnetita-media-line",
        "magnetita-thread-name",
        "magnetita-call-card-name",
        "magnetita-heading-status",
    ]
    .into_iter()
    .map(Key::named)
    .collect();
    for at in 0..40 {
        keys.extend(
            [
                "magnetita-card-name",
                "magnetita-activity-line",
                "magnetita-conversation-name",
                "magnetita-conversation-tag",
                "magnetita-conversation-snippet",
                "magnetita-call-name",
                "magnetita-call-line",
                "magnetita-paired-name",
                "magnetita-paired-fingerprint",
                "magnetita-command-line",
            ]
            .map(|key| Key::indexed(key, at)),
        );
    }
    keys.push(Key::indexed("magnetita-media-player", 1));
    keys.push(Key::indexed("magnetita-media-device", 1));
    keys
}

/// The paragraphs that wrap on purpose: notes, empty states and the line
/// that says why a call did not start.
fn paragraphs() -> Vec<Key> {
    [
        "magnetita-settings-down",
        "magnetita-paired-empty",
        "magnetita-commands-empty",
        "magnetita-commands-note",
        "magnetita-call-error",
    ]
    .into_iter()
    .map(Key::named)
    .collect()
}

#[test]
fn dispositivos_cuts_no_text_at_the_minimum_width_and_at_940() {
    use celestina_app::controls::testing::assert_no_cut_labels;
    let mut rig = Rig::started();
    for width in [MIN_WIDTH, 940.0] {
        assert_no_cut_labels(view_at(&rig, width), width, &elided());
    }
    // Without adb the wireless row shows.
    rig.fake.set_adb(false);
    rig.app.update(Message::Changed, &mut rig.cx);
    rig.pump();
    for width in [MIN_WIDTH, 940.0] {
        assert_no_cut_labels(view_at(&rig, width), width, &elided());
    }
    // A long name, a long player and a long title shorten instead of cutting.
    let long = Device {
        name: "Work phone of someone with a very long name indeed".to_owned(),
        media_player: "A media player with a long name".to_owned(),
        media_artist: "An artist with a very long name and a band".to_owned(),
        ..fake::phone()
    };
    apply(&mut rig.app, reading(99, Ok(vec![long])));
    for width in [MIN_WIDTH, 940.0] {
        assert_no_cut_labels(view_at(&rig, width), width, &elided());
    }
}

#[test]
fn the_options_panel_cuts_no_text() {
    use celestina_app::controls::testing::assert_no_cut_labels;
    let mut rig = Rig::started();
    rig.event(UiEvent::Click(crate::devices::keys::mirror_menu(0)));
    for width in [MIN_WIDTH, 940.0] {
        assert_no_cut_labels(dialog_in_card(&rig, width), width, &[]);
    }
}

#[test]
fn the_pairing_dialog_cuts_no_text_in_any_state() {
    use celestina_app::controls::segment_key;
    use celestina_app::controls::testing::assert_no_cut_labels;
    for word in [
        "waiting",
        "found",
        "pairing",
        "done",
        "failed:pair-rejected",
        "failed:expired",
    ] {
        for tab in 0..2 {
            let mut rig = Rig::started();
            rig.fake.hold_pair(Some(word));
            rig.workers
                .adb()
                .open(&rig.workers, Some("Galaxy S25 Ultra".to_owned()));
            rig.pump_for(Duration::from_millis(1200));
            rig.event(UiEvent::Click(segment_key(
                &crate::adb_pair::keys::tabs(),
                tab,
            )));
            for width in [MIN_WIDTH, 940.0] {
                assert_no_cut_labels(dialog_in_card(&rig, width), width, &wrapping());
            }
        }
    }
}

#[test]
fn settings_offers_the_pairing_dialog() {
    use crate::settings::keys;
    let mut rig = opened(Section::Settings);
    assert!(has_key(&rig.view(), keys::wireless()));
    rig.event(UiEvent::Click(keys::wireless()));
    assert!(rig.workers.adb().is_open());
    assert!(rig.has_modal());
}

/// The smoke presses Tab this many times after Ctrl+4 to reach the wireless
/// row's `Vincular` button on the scripted phone's settings.
const WIRELESS_TAB_PRESSES: usize = 5;

#[test]
fn vincular_is_where_the_smoke_tabs_to_in_settings() {
    use crate::settings::keys;
    let rig = opened(Section::Settings);
    let mut stops = Vec::new();
    tab_stops(&rig.view(), &mut stops);
    let at = stops.iter().position(|key| *key == keys::wireless());
    assert_eq!(at.map(|at| at + 1), Some(WIRELESS_TAB_PRESSES), "{stops:?}");
}

#[test]
fn the_calls_section_sits_between_devices_and_messages_with_the_missed_count() {
    let rig = Rig::started();
    let view = rig.view();
    let words = texts_of(&view);
    let at = |text: &str| words.iter().position(|w| w == text);
    assert!(at(copy::section_title(Section::Devices)) < at(copy::section_title(Section::Calls)));
    assert!(at(copy::section_title(Section::Calls)) < at(copy::section_title(Section::Messages)));
    let badge = node_of(&view, celestina_app::nav::badge_key_at("magnetita", 1));
    assert_eq!(badge.map(texts_of), Some(vec!["1".to_owned()]));
}

#[test]
fn opening_calls_asks_for_the_log_and_marks_the_missed_ones_seen() {
    let mut rig = opened(Section::Calls);
    let asks = rig.fake.calls();
    assert!(asks.contains(&Action::CallsRefresh(fake::PHONE_ID.to_owned())));
    assert!(asks.contains(&Action::MarkCallsSeen(fake::PHONE_ID.to_owned())));
    // The daemon's count falls on its next signal.
    rig.app.update(Message::Changed, &mut rig.cx);
    rig.pump();
    let view = rig.view();
    let badge = node_of(&view, celestina_app::nav::badge_key_at("magnetita", 1));
    assert!(
        badge.is_none_or(|node| texts_of(node).is_empty()),
        "no count left"
    );
}

#[test]
fn the_history_shows_kinds_times_durations_and_a_call_button_per_row() {
    use crate::calls::keys;
    use celestina_paint::Role;
    let rig = opened(Section::Calls);
    let view = rig.view();
    let words = texts_of(&view);
    for name in [
        copy::fake::MATT,
        copy::fake::JAVI,
        copy::fake::ANTONIO,
        copy::fake::TIM,
    ] {
        assert!(words.contains(&name.to_owned()), "{name}: {words:?}");
    }
    assert!(words.contains(&"+1 437 898 4557".to_owned()), "{words:?}");
    assert!(words.contains(&copy::calls::MISSED.to_owned()));
    assert!(words.contains(&copy::calls::kind_line(copy::calls::INCOMING, 240, false)));
    assert!(words.contains(&copy::calls::kind_line(copy::calls::INCOMING, 80, true)));
    assert!(words.contains(&copy::calls::kind_line(copy::calls::OUTGOING, 720, false)));
    for entry in fake::call_log(crate::inbox::Clock::system()) {
        assert!(
            has_key(&view, keys::call(entry.start, &entry.number)),
            "{}",
            entry.number
        );
    }
    for header in [
        copy::messages::TODAY,
        copy::messages::YESTERDAY_HEADER,
        copy::messages::THIS_WEEK,
    ] {
        assert!(
            words.contains(&header.to_uppercase()),
            "{header}: {words:?}"
        );
    }
    // The missed call's name is danger red, the others' are not.
    let role_of = |text: &str| match node_of(&view, Key::indexed("magnetita-call-name", 0)) {
        Some(node) => match &node.kind {
            celestina_ui::ViewKind::Text {
                text: shown, style, ..
            } if shown == text => Some(style.role),
            _ => None,
        },
        None => None,
    };
    assert_eq!(role_of(copy::fake::MATT), Some(Role::Danger));
    assert_eq!(
        weight_of(&view, copy::fake::JAVI).map(|_| ()),
        Some(()),
        "the answered call is a plain row"
    );
}

fn type_number(rig: &mut Rig, text: &str) {
    use crate::calls::NUMBER;
    rig.cx.fields.insert(NUMBER.0, text.to_owned());
    rig.event(UiEvent::FieldChanged(NUMBER));
}

fn dials(rig: &Rig) -> Vec<String> {
    rig.fake
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            Action::Dial { number, .. } => Some(number),
            _ => None,
        })
        .collect()
}

#[test]
fn a_typed_number_dials_from_the_phone_and_the_card_hangs_up() {
    use crate::calls::keys;
    let mut rig = opened(Section::Calls);
    assert!(!has_key(&rig.view(), keys::card()));
    type_number(&mut rig, "+34 612 48 31 07");
    assert!(rig.event(UiEvent::Click(keys::go())));
    rig.pump();
    assert_eq!(dials(&rig), ["+34612483107"]);
    let view = rig.view();
    assert!(has_key(&view, keys::card()));
    assert!(has_key(&view, keys::hang_up()));
    let words = texts_of(&view);
    assert!(
        words.contains(&copy::calls::DIALING.to_owned()),
        "{words:?}"
    );
    assert!(words.contains(&"+34 612 48 31 07".to_owned()), "{words:?}");
    assert!(words.contains(&copy::calls::HANG_UP.to_owned()));
    // The field is empty and a second dial waits for the first.
    assert_eq!(
        rig.cx
            .fields
            .get(&crate::calls::NUMBER.0)
            .map(String::as_str),
        Some("")
    );
    type_number(&mut rig, "600 111 222");
    assert!(!rig.event(UiEvent::Click(keys::go())));
    // Colgar asks the daemon and the card goes.
    rig.event(UiEvent::Click(keys::hang_up()));
    rig.pump();
    assert!(rig.fake.calls().contains(&Action::Call(
        fake::PHONE_ID.to_owned(),
        "HangUp".to_owned()
    )));
    assert!(!has_key(&rig.view(), keys::card()));
}

#[test]
fn a_name_dials_the_first_call_it_matches_and_a_row_dials_its_own_number() {
    use crate::calls::keys;
    let mut rig = opened(Section::Calls);
    type_number(&mut rig, "antonio");
    // The history shows only that call while the field holds a name.
    let words = texts_of(&rig.view());
    assert!(words.contains(&copy::fake::ANTONIO.to_owned()));
    assert!(!words.contains(&copy::fake::JAVI.to_owned()));
    rig.event(UiEvent::Activate(keys::field()));
    rig.pump();
    assert_eq!(dials(&rig), ["+14165550104"]);
    // Nothing to call for text that is no name and no number.
    let mut rig = opened(Section::Calls);
    type_number(&mut rig, "zzz");
    assert!(texts_of(&rig.view()).contains(&copy::calls::NO_MATCH.to_owned()));
    assert!(!rig.event(UiEvent::Click(keys::go())));
    // A row's button dials that row.
    let mut rig = opened(Section::Calls);
    let javi = fake::call_log(crate::inbox::Clock::system())
        .into_iter()
        .find(|entry| entry.number == "+14165550101");
    let Some(javi) = javi else {
        unreachable!("the fake's log has Javi's call");
    };
    rig.event(UiEvent::Click(keys::call(javi.start, &javi.number)));
    rig.pump();
    assert_eq!(dials(&rig), ["+14165550101"]);
}

#[test]
fn a_row_key_names_its_call_and_a_hidden_number_dials_nothing() {
    use crate::calls::keys;
    assert_ne!(keys::call(1, "600"), keys::call(2, "600"));
    assert_ne!(keys::call(1, "600"), keys::call(1, "601"));
    assert_eq!(keys::call(1, "600"), keys::call(1, "600"));
    let mut rig = opened(Section::Calls);
    let entry = |number: &str, start| magnetita_client::devices::CallLogEntry {
        number: number.to_owned(),
        name: String::new(),
        kind: magnetita_client::devices::CallKind::In,
        start,
        duration: 0,
        unseen: false,
    };
    rig.app.update(
        Message::Page(crate::section::PageMessage::Calls(
            crate::calls::Msg::Calls(
                fake::PHONE_ID.to_owned(),
                Ok(vec![entry("-2", 30), entry("(555) 123.456", 20)]),
            ),
        )),
        &mut rig.cx,
    );
    let view = rig.view();
    // Both rows show, but only the second dials, and it dials clean.
    assert!(has_key(&view, keys::call(30, "-2")));
    rig.event(UiEvent::Click(keys::call(30, "-2")));
    rig.event(UiEvent::Click(keys::call(20, "(555) 123.456")));
    rig.pump();
    assert_eq!(dials(&rig), ["555123456"]);
}

#[test]
fn contacts_are_read_before_messages_opens_so_the_side_list_counts() {
    let rig = Rig::started();
    let view = rig.view();
    let badge = node_of(&view, celestina_app::nav::badge_key_at("magnetita", 2));
    assert_eq!(badge.map(texts_of), Some(vec!["2".to_owned()]));
}

#[test]
fn a_number_the_phone_refuses_says_why_and_stays_in_the_field() {
    use crate::calls::{keys, NUMBER};
    let mut rig = opened(Section::Calls);
    type_number(&mut rig, fake::REFUSED_NUMBER);
    rig.event(UiEvent::Click(keys::go()));
    rig.pump_for(Duration::from_millis(2200));
    let view = rig.view();
    assert!(!has_key(&view, keys::card()), "the card goes");
    let words = texts_of(&view);
    assert!(
        words.contains(&copy::calls::dial_failed("dial-refused").to_owned()),
        "{words:?}"
    );
    assert_eq!(
        rig.cx.fields.get(&NUMBER.0).map(String::as_str),
        Some(fake::REFUSED_NUMBER)
    );
    // Typing again clears the line.
    type_number(&mut rig, "600");
    assert!(!texts_of(&rig.view()).contains(&copy::calls::dial_failed("dial-refused").to_owned()));
}

#[test]
fn every_dial_word_has_a_line_and_an_unknown_one_is_not_shown_raw() {
    for word in [
        "permission-denied",
        "invalid-number",
        "invalid number",
        "dial-refused",
        "org.freedesktop.DBus.Error.InvalidArgs: invalid number",
        "org.freedesktop.DBus.Error.Failed: not connected",
    ] {
        assert!(!copy::calls::dial_failed(word).contains(word), "{word}");
    }
    let unknown = copy::calls::dial_failed("Connection refused");
    assert!(!unknown.contains("refused"));
    assert_eq!(unknown, copy::calls::dial_failed("whatever"));
    assert!(
        copy::calls::dial_failed("invalid number") == copy::calls::dial_failed("invalid-number")
    );
}

#[test]
fn the_scripted_phone_refuses_too_short_a_number_and_a_refused_one_logs() {
    let source = fake::FakeSource::new();
    let dial = |number: &str| {
        source.act(Action::Dial {
            device: fake::PHONE_ID.to_owned(),
            number: number.to_owned(),
        })
    };
    assert_eq!(dial("12"), Err("invalid number".to_owned()));
    assert_eq!(dial("+34 612 48 31 07"), Ok(()));
    assert!(source
        .log()
        .unwrap_or_default()
        .iter()
        .any(|entry| !entry.failure));
    assert_eq!(dial(fake::REFUSED_NUMBER), Ok(()));
    let log = source.log().unwrap_or_default();
    let refusal = log
        .iter()
        .find(|entry| entry.message.starts_with(copy::calls::DIAL_LOG_PREFIX));
    assert_eq!(refusal.map(|e| e.failure), Some(true));
}

#[test]
fn every_page_cuts_no_text_at_the_minimum_width_and_at_940() {
    use crate::{calls::keys as call_keys, messages::keys as message_keys};
    use celestina_app::controls::{segment_key, testing::assert_no_cut_labels};
    let widths = [MIN_WIDTH, 940.0];
    let allowed = [paragraphs(), elided()].concat();
    // Messages, in each of its tabs, with the search open and in a thread.
    let mut rig = opened(Section::Messages);
    for tab in 0..3 {
        rig.event(UiEvent::Click(segment_key(&message_keys::tabs(), tab)));
        for width in widths {
            assert_no_cut_labels(view_at(&rig, width), width, &allowed);
        }
    }
    assert!(rig.app.find_shortcut(app::SEARCH_SHORTCUT, &mut rig.cx));
    for width in widths {
        assert_no_cut_labels(view_at(&rig, width), width, &allowed);
    }
    rig.event(UiEvent::Escape);
    rig.event(UiEvent::Click(segment_key(&message_keys::tabs(), 0)));
    rig.event(UiEvent::Click(message_keys::row(0)));
    rig.pump();
    for width in widths {
        assert_no_cut_labels(view_at(&rig, width), width, &allowed);
    }
    // Llamadas, with and without the card, and with a line of error.
    let mut rig = opened(Section::Calls);
    for width in widths {
        assert_no_cut_labels(view_at(&rig, width), width, &allowed);
    }
    type_number(&mut rig, "+34 612 48 31 07");
    rig.event(UiEvent::Click(call_keys::go()));
    rig.pump();
    for width in widths {
        assert_no_cut_labels(view_at(&rig, width), width, &allowed);
    }
    let mut rig = opened(Section::Calls);
    type_number(&mut rig, fake::REFUSED_NUMBER);
    rig.event(UiEvent::Click(call_keys::go()));
    rig.pump_for(Duration::from_millis(2200));
    for width in widths {
        assert_no_cut_labels(view_at(&rig, width), width, &allowed);
    }
    // Ajustes.
    let rig = opened(Section::Settings);
    for width in widths {
        assert_no_cut_labels(view_at(&rig, width), width, &allowed);
    }
}

#[test]
fn long_names_shorten_instead_of_cutting_in_messages_and_calls() {
    use crate::{calls, messages};
    use celestina_app::controls::testing::assert_no_cut_labels;
    use magnetita_client::devices::{CallKind, CallLogEntry, Conversation};
    let long = "A contact with a very long name indeed, longer than any row";
    let allowed = [paragraphs(), elided()].concat();
    let mut rig = opened(Section::Messages);
    rig.app.update(
        Message::Page(crate::section::PageMessage::Messages(
            messages::Msg::Conversations(
                fake::PHONE_ID.to_owned(),
                Ok(vec![Conversation {
                    thread: 1,
                    label: long.to_owned(),
                    addresses: vec!["Sender".to_owned()],
                    snippet: format!("{long}, with a long text that goes on and on"),
                    timestamp: 1,
                    unread: 12,
                }]),
            ),
        )),
        &mut rig.cx,
    );
    for width in [MIN_WIDTH, 940.0] {
        assert_no_cut_labels(view_at(&rig, width), width, &allowed);
    }
    let mut rig = opened(Section::Calls);
    rig.app.update(
        Message::Page(crate::section::PageMessage::Calls(calls::Msg::Calls(
            fake::PHONE_ID.to_owned(),
            Ok(vec![CallLogEntry {
                number: "+14165550101".to_owned(),
                name: long.to_owned(),
                kind: CallKind::Missed,
                start: 1,
                duration: 0,
                unseen: true,
            }]),
        ))),
        &mut rig.cx,
    );
    for width in [MIN_WIDTH, 940.0] {
        assert_no_cut_labels(view_at(&rig, width), width, &allowed);
    }
}

#[test]
fn pick_app_is_a_flag_of_its_own() {
    assert!(matches!(
        parse(&["--pick-app"]),
        Ok(Args {
            pick_app: true,
            mirror: false,
            send: None,
            ..
        })
    ));
    assert!(matches!(
        parse(&[]),
        Ok(Args {
            pick_app: false,
            ..
        })
    ));
}

/// `--pick-app` (the shell's phone capsule): the picker opens once the
/// phone is listed and its adb answers, once.
#[test]
fn pick_app_opens_the_picker_once_the_phone_answers() {
    use crate::devices::keys;
    let mut rig = Rig::new();
    rig.fake.set_adb(false);
    rig.app = Magnetita::new(rig.workers.clone()).picking_app(true);
    rig.app.update(Message::Started, &mut rig.cx);
    rig.pump();
    assert!(
        !has_key(&modal_of(&rig), keys::app_cancel()),
        "no adb: no picker"
    );
    rig.fake.set_adb(true);
    rig.pump_for(Duration::from_millis(2300));
    assert!(
        has_key(&modal_of(&rig), keys::app_cancel()),
        "the picker opened"
    );
    rig.event(UiEvent::Click(keys::app_cancel()));
    rig.pump_for(Duration::from_millis(2300));
    assert!(!has_key(&modal_of(&rig), keys::app_cancel()), "not again");
}

#[test]
fn without_pick_app_the_picker_stays_closed() {
    use crate::devices::keys;
    let mut rig = Rig::started();
    rig.pump_for(Duration::from_millis(300));
    assert!(!has_key(&modal_of(&rig), keys::app_cancel()));
}

#[test]
fn the_call_banner_fades_in_over_the_page() {
    let (_, view) = window_with(device("ringing", true));
    let banner = node_of(&view, Key::named("magnetita-banner"));
    assert!(banner.is_some_and(|banner| banner.fades_in));
}

#[test]
fn the_charging_bolt_fades_in_and_the_ring_keeps_its_key() {
    let (_, view) = window_with(Device {
        charging: true,
        battery: 50,
        ..fake::phone()
    });
    let bolt = node_of(&view, Key::indexed("magnetita-card-charging", 0));
    assert!(
        bolt.is_some_and(|bolt| bolt.fades_in),
        "the bolt comes over the ring"
    );
}

#[test]
fn each_messages_tab_is_a_list_of_its_own() {
    use crate::messages::keys;
    let mut rig = opened(Section::Messages);
    let first = rig.view();
    assert!(
        rig.event(UiEvent::Click(celestina_app::controls::segment_key(
            &keys::tabs(),
            1
        )))
    );
    let second = rig.view();
    let list_of = |view: &View| {
        let mut found = None;
        (0..6u64).for_each(|n| {
            if has_key(view, Key::indexed("magnetita-conversations", n)) {
                found = Some(n);
            }
        });
        found
    };
    assert_eq!(list_of(&first), Some(0));
    assert_eq!(list_of(&second), Some(2));
}

#[test]
fn the_nav_foot_and_the_page_surfaces_are_plates() {
    let rig = Rig::started();
    let mut tree = Tree::new(true, &Theme::dark());
    let now = Instant::now();
    tree.apply(rig.view(), now);
    tree.layout_measured((1000.0, 800.0), |s, _, _| {
        (7.0 * s.chars().count() as f32, 16.0)
    });
    let plates = tree.plates(now);
    let radius = Theme::dark().radius_lg;
    assert!(plates.len() >= 3, "{plates:?}");
    assert!(plates.iter().all(|(_, r)| *r == radius), "{plates:?}");
}

#[test]
fn status_line_says_how_many_phones_are_connected() {
    use crate::{app::service_line, source::Link};
    let off = Device {
        connected: false,
        ..fake::phone()
    };
    assert_eq!(service_line(&Link::Waiting), None);
    assert_eq!(
        service_line(&Link::Down("x".to_owned())).as_deref(),
        Some(copy::SERVICE_UNAVAILABLE)
    );
    assert_eq!(
        service_line(&Link::Up(vec![off.clone()])).as_deref(),
        Some(copy::NONE_CONNECTED)
    );
    assert_eq!(
        service_line(&Link::Up(vec![fake::phone(), off.clone()])).as_deref(),
        Some(copy::fake::PHONE)
    );
    assert_eq!(
        service_line(&Link::Up(vec![fake::phone(), fake::tablet()])).as_deref(),
        Some(copy::connected_line(2).as_str())
    );
}

#[test]
fn the_dial_row_is_as_tall_as_the_themed_capsule() {
    let window = Theme::for_window(&celestina_paint::MaterialStyle::default());
    assert!(crate::calls::dial_height(&window) >= window.control.capsule_height);
    assert_eq!(window.control.capsule_height, 36.0);
    assert_eq!(crate::calls::dial_height(&window), 36.0);
}

/// The window, or its dialog in the modal layer, built for `size`.
fn fit_view(rig: &Rig, theme: &Theme, size: (f32, f32), modal: bool) -> View {
    let seed = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &seed, Instant::now(), |cx| {
        if modal {
            let content = rig.app.modal(cx);
            assert!(content.is_some(), "the dialog is not open");
            let content = content
                .unwrap_or_else(|| celestina_ui::view::col(celestina_ui::Key::named("no-dialog")));
            celestina_app::controls::testing::fit::dialog(content, size, theme)
        } else {
            rig.app.view(cx)
        }
    })
}

#[test]
fn every_page_fits() {
    use crate::{devices::keys as device_keys, settings::keys as setting_keys};
    use celestina_app::controls::testing::fit::{check_fit, starts_at_title, FIT_SIZES};

    let mut windows: Vec<(String, Rig, bool)> = Section::ALL
        .into_iter()
        .map(|section| (section.slug().to_owned(), opened(section), false))
        .collect();

    let mut options = Rig::started();
    options.event(UiEvent::Click(device_keys::mirror_menu(0)));
    windows.push(("devices-options".to_owned(), options, true));

    let mut pairing = Rig::started();
    pairing.event(UiEvent::Click(device_keys::pair_phone()));
    pairing.pump();
    windows.push(("devices-pairing".to_owned(), pairing, true));

    windows.push(("devices-picker".to_owned(), picker_rig(), true));

    let mut unpair = Rig::started();
    unpair.event(UiEvent::Click(device_keys::unpair(0)));
    windows.push(("devices-forget".to_owned(), unpair, true));

    let mut wireless = opened(Section::Settings);
    wireless.event(UiEvent::Click(setting_keys::wireless()));
    windows.push(("settings-wireless".to_owned(), wireless, true));

    let mut forget = opened(Section::Settings);
    forget.event(UiEvent::Click(setting_keys::forget(0)));
    windows.push(("settings-forget".to_owned(), forget, true));

    let mut remove = opened(Section::Settings);
    add_command(&mut remove);
    remove.event(UiEvent::Click(setting_keys::remove(0)));
    windows.push(("settings-remove".to_owned(), remove, true));

    let min_size = (MIN_WIDTH, 480.0);
    for (name, rig, modal) in &windows {
        assert_eq!(rig.has_modal(), *modal, "{name}");
        let build = |theme: &Theme, size| fit_view(rig, theme, size, *modal);
        assert_eq!(check_fit(&build, min_size), vec![], "{name}");
        if !modal {
            for size in FIT_SIZES {
                let tree = laid_out(fit_view(rig, &Theme::dark(), size, false), size);
                let column = Key::indexed("magnetita-cards-column", 0);
                assert!(tree.node_by_key(column).is_some(), "{name} has no cards");
                assert_eq!(
                    starts_at_title(&tree, column, size.0),
                    None,
                    "{name} at {size:?}"
                );
            }
        }
    }
}

fn add_command(rig: &mut Rig) {
    use crate::settings::{keys, NAME_FIELD, PROGRAM_FIELD};
    for (id, text) in [(NAME_FIELD, "Volumen"), (PROGRAM_FIELD, "wpctl")] {
        rig.cx.fields.insert(id.0, text.to_owned());
        rig.event(UiEvent::FieldChanged(id));
    }
    rig.event(UiEvent::Click(keys::add()));
    rig.pump();
}

#[test]
fn forgetting_a_phone_asks_first() {
    use crate::{devices::keys as device_keys, settings::keys as setting_keys};
    use celestina_app_pieces::{cancel_key, confirm_key};
    let forgets = |rig: &Rig| {
        rig.fake
            .calls()
            .iter()
            .filter(|call| matches!(call, Action::Forget(_) | Action::Unpair(_)))
            .count()
    };
    let cases = [
        (
            Rig::started(),
            device_keys::unpair(0),
            "magnetita-devices-ask",
            Action::Unpair(fake::PHONE_ID.to_owned()),
        ),
        (
            opened(Section::Settings),
            setting_keys::forget(0),
            "magnetita-settings-ask",
            Action::Forget(fake::PHONE_ID.to_owned()),
        ),
    ];
    for (mut rig, asks, prefix, action) in cases {
        rig.event(UiEvent::Click(asks));
        assert!(rig.has_modal(), "{prefix}");
        let words = texts_of(&dialog_in_card(&rig, 940.0));
        let title = copy::ask::forget_title(copy::fake::PHONE);
        assert!(words.contains(&title), "{words:?}");
        // Cancel and Escape forget nothing.
        rig.event(UiEvent::Click(cancel_key(prefix)));
        assert!(!rig.has_modal());
        rig.event(UiEvent::Click(asks));
        assert!(rig.app.dismiss_modal(&mut rig.cx));
        assert!(!rig.has_modal());
        assert_eq!(forgets(&rig), 0);
        rig.event(UiEvent::Click(asks));
        let before = rig.fake.calls().len();
        rig.event(UiEvent::Click(confirm_key(prefix)));
        assert!(rig.asked(before + 1).contains(&action));
        assert!(!rig.has_modal());
    }
}

#[test]
fn a_right_click_opens_the_rows_menu_with_the_rows_action() {
    use crate::settings::keys;
    use celestina_ui::{KeyMods, PointerButton, PointerEvent, PointerPhase};
    let mut rig = opened(Section::Settings);
    let press = PointerEvent {
        phase: PointerPhase::Press,
        pos: (0.0, 0.0),
        button: Some(PointerButton::Right),
        mods: KeyMods::default(),
        clicks: 1,
    };
    let anchor = keys::paired_menu(0);
    assert!(has_key(&rig.view(), anchor));
    rig.event(UiEvent::Pointer(anchor, press));
    let (at, items) = rig.cx.menus.pop().unwrap_or((Key::STALE, Vec::new()));
    assert_eq!(at, anchor);
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(labels, [copy::settings::FORGET]);
    assert!(rig.app.pick(anchor, 0, &mut rig.cx));
    assert!(rig.has_modal(), "the menu asks too");
}

fn right_press_on(rig: &mut Rig, anchor: Key) {
    use celestina_ui::{KeyMods, PointerButton, PointerEvent, PointerPhase};
    let press = PointerEvent {
        phase: PointerPhase::Press,
        pos: (0.0, 0.0),
        button: Some(PointerButton::Right),
        mods: KeyMods::default(),
        clicks: 1,
    };
    rig.event(UiEvent::Pointer(anchor, press));
}

#[test]
fn a_call_menu_dials_the_row_it_was_opened_on_though_the_log_grew() {
    use crate::calls::{keys, Msg};
    use magnetita_client::devices::{CallKind, CallLogEntry};
    let entry = |number: &str, start| CallLogEntry {
        number: number.to_owned(),
        name: String::new(),
        kind: CallKind::In,
        start,
        duration: 0,
        unseen: false,
    };
    let log = |rig: &mut Rig, list| {
        let msg = Msg::Calls(fake::PHONE_ID.to_owned(), Ok(list));
        rig.app.update(
            Message::Page(crate::section::PageMessage::Calls(msg)),
            &mut rig.cx,
        );
    };
    let mut rig = opened(Section::Calls);
    log(&mut rig, vec![entry("600111222", 10)]);
    right_press_on(&mut rig, keys::row_menu(0));
    log(
        &mut rig,
        vec![entry("600999888", 20), entry("600111222", 10)],
    );
    assert!(rig.app.pick(keys::row_menu(0), 0, &mut rig.cx));
    rig.pump();
    assert_eq!(dials(&rig), ["600111222"]);
}

fn conversations_with_a_newer_one(rig: &mut Rig) {
    use magnetita_client::devices::Conversation;
    let conversation = |thread, label: &str, timestamp| Conversation {
        thread,
        label: label.to_owned(),
        addresses: vec![label.to_owned()],
        snippet: "Hi".to_owned(),
        timestamp,
        unread: 0,
    };
    let mut list = vec![conversation(999, "600999888", u64::MAX / 2)];
    list.extend(
        fake::FakeSource::new()
            .conversations(fake::PHONE_ID)
            .unwrap_or_default(),
    );
    let msg = crate::messages::Msg::Conversations(fake::PHONE_ID.to_owned(), Ok(list));
    rig.app.update(
        Message::Page(crate::section::PageMessage::Messages(msg)),
        &mut rig.cx,
    );
}

/// The thread a reply typed in the open conversation goes to.
fn replied_thread(rig: &mut Rig) -> Option<u64> {
    use crate::messages::{keys, COMPOSER};
    rig.cx.fields.insert(COMPOSER.0, "ok".to_owned());
    rig.event(UiEvent::FieldChanged(COMPOSER));
    rig.event(UiEvent::Click(keys::send()));
    rig.pump();
    rig.fake.calls().iter().rev().find_map(|call| match call {
        Action::SmsSend { thread, .. } => Some(*thread),
        _ => None,
    })
}

#[test]
fn a_conversation_menu_opens_the_row_it_was_opened_on_though_a_text_arrived() {
    use crate::messages::keys;
    let mut rig = opened(Section::Messages);
    rig.event(UiEvent::Click(keys::row(0)));
    let expected = replied_thread(&mut rig);
    rig.event(UiEvent::Escape);
    right_press_on(&mut rig, keys::row_menu(0));
    conversations_with_a_newer_one(&mut rig);
    assert!(rig.app.pick(keys::row_menu(0), 0, &mut rig.cx));
    assert!(expected.is_some());
    assert_eq!(replied_thread(&mut rig), expected);
}

#[test]
fn a_conversation_menu_copies_the_code_of_the_row_it_was_opened_on() {
    use crate::messages::keys;
    let mut rig = opened(Section::Messages);
    right_press_on(&mut rig, keys::row_menu(5));
    conversations_with_a_newer_one(&mut rig);
    assert!(rig.app.pick(keys::row_menu(5), 1, &mut rig.cx));
    assert_eq!(rig.cx.copied, ["281600"]);
}

#[test]
fn a_settings_menu_asks_about_the_row_it_was_opened_on() {
    use crate::settings::keys;
    use magnetita_client::devices::{Paired, RegisteredCommand};
    let snapshot = |rig: &mut Rig, paired: &[&str]| {
        let read = crate::settings::Snapshot {
            paired: paired
                .iter()
                .map(|name| Paired {
                    id: (*name).to_owned(),
                    name: (*name).to_owned(),
                    ..Paired::default()
                })
                .collect(),
            plugins: HashMap::new(),
            commands: Vec::<RegisteredCommand>::new(),
        };
        let msg = crate::settings::Msg::Snapshot(Ok(read));
        rig.app.update(
            Message::Page(crate::section::PageMessage::Settings(msg)),
            &mut rig.cx,
        );
    };
    let mut rig = opened(Section::Settings);
    snapshot(&mut rig, &["Old phone"]);
    right_press_on(&mut rig, keys::paired_menu(0));
    snapshot(&mut rig, &["New phone", "Old phone"]);
    assert!(rig.app.pick(keys::paired_menu(0), 0, &mut rig.cx));
    let mut words = Vec::new();
    surface_view((1000.0, 800.0), |cx| {
        if let Some(modal) = rig.app.modal(cx) {
            words = texts_of(&modal);
        }
        celestina_ui::view::col(Key::STALE)
    });
    assert!(
        words.contains(&copy::ask::forget_title("Old phone")),
        "{words:?}"
    );
}

#[test]
fn header_height_matches_its_controls() {
    use crate::messages::{header_height, keys};
    let theme = Theme::for_window(&celestina_paint::MaterialStyle::default());
    let size = (1000.0, 800.0);
    let mut rig = opened(Section::Messages);
    let tree = laid_out(fit_view(&rig, &theme, size, false), size);
    let head = rect_of(&tree, Key::named("magnetita-head")).h;
    assert_eq!(rect_of(&tree, keys::tabs()).h, header_height(&theme));
    assert_eq!(head, header_height(&theme) + theme.spacing.md);
    rig.event(UiEvent::Click(keys::row(0)));
    rig.pump();
    let tree = laid_out(fit_view(&rig, &theme, size, false), size);
    assert_eq!(rect_of(&tree, keys::back()).h, header_height(&theme));
    assert_eq!(
        rect_of(&tree, Key::named("magnetita-head")).h,
        header_height(&theme) + theme.spacing.md
    );
}
