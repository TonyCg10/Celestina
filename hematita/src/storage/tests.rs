//! Almacenamiento against temporary folders and the fake actions: the
//! locations with their fill, browsing up and down, a scan with its progress
//! and its cancel, the analysed split, the two filters, marks and the trash,
//! the keys that must never trash or delete, and the folder argument and its
//! hand-off. Every read is of a temporary folder (and the locations list a
//! fixture); nothing is trashed or deleted: the fake actions record.

use crate::tests::{measure, texts};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

use celestina_app::{App, ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::Theme;
use celestina_ui::{FieldId, Interaction, Key, KeyMods, ListKey, Tree, UiEvent, View, ViewKind};
use celestina_wayland::{InputEvent, Modifiers};
use hematita_engine::{
    locations::{Location, LocationKind},
    scan::AnalysisEvent,
    storage_actions::ActionKind,
};

use super::{
    analysis::{row_key, LIST_SHARE},
    cancel_scan_key, confirm_key, crumb_key, crumb_root_key, delete_key, details_key,
    duplicates_filter_key, empty_filter_key, folder_key,
    locations::share,
    map_key, open_key, scan_key, trash_key, usage_key, DupRow, Handled, Ids, Mode, Msg, Storage,
};
use crate::{
    actions::{Actions, Recorder, Request},
    activation,
    app::{Hematita, Message},
    args::Args,
    fake::Mode as FakeMode,
    processes::table::size_text,
    section::Section,
};
use celestina_app::controls::testing::rect_of;

const WINDOW: (f32, f32) = (1000.0, 680.0);

/// A folder under the system's temporary directory, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!(
            "hematita-rust-storage-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let made = fs::create_dir_all(&root);
        assert!(made.is_ok(), "a temporary folder: {made:?}");
        Scratch(root)
    }

    fn file(&self, relative: &str, bytes: &[u8]) {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            let made = fs::create_dir_all(parent);
            assert!(made.is_ok(), "a temporary folder: {made:?}");
        }
        let written = fs::write(path, bytes);
        assert!(written.is_ok(), "a temporary file: {written:?}");
    }

    fn folder(&self, relative: &str) {
        let made = fs::create_dir_all(self.0.join(relative));
        assert!(made.is_ok(), "a temporary folder: {made:?}");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn page() -> (Storage, Recorder, mpsc::Receiver<Msg>) {
    let actions = Actions::of(FakeMode::Fake);
    let recorder = match &actions {
        Actions::Fake(recorder) => recorder.clone(),
        Actions::Real => Recorder::default(),
    };
    let (tx, rx) = mpsc::channel();
    (Storage::with_channel(actions, tx), recorder, rx)
}

/// Applies the workers' answers until `done` holds; panics after ten
/// seconds.
fn pump(page: &mut Storage, rx: &mpsc::Receiver<Msg>, done: impl Fn(&Storage) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(page) {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "the workers did not answer in time");
        if let Ok(msg) = rx.recv_timeout(left) {
            page.apply(msg);
        }
    }
}

/// Browses `root` and waits for its listing.
fn browsing(page: &mut Storage, rx: &mpsc::Receiver<Msg>, root: &Path) {
    assert!(page.open_path(root.to_path_buf()));
    pump(page, rx, |page| {
        page.listed.as_deref() == page.stack().last().map(PathBuf::as_path)
    });
}

/// Scans `root` and waits for the analysis.
fn analysed(page: &mut Storage, rx: &mpsc::Receiver<Msg>, root: &Path) {
    browsing(page, rx, root);
    page.scan_here();
    pump(page, rx, |page| page.mode() == Mode::Analysed);
}

fn surface_look(theme: &Theme) -> SurfaceLook<'_> {
    SurfaceLook {
        theme,
        size: WINDOW,
        text_scale: 1.0,
        reduced_motion: true,
    }
}

fn built(build: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    ControlSurface::new().build(&surface_look(&theme), &tree, Instant::now(), build)
}

fn words(page: &Storage) -> Vec<String> {
    let mut out = Vec::new();
    texts(&built(|cx| page.view(cx)), &mut out);
    out
}

fn laid_out(view: View) -> Tree {
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(view, Instant::now());
    tree.layout_measured(WINDOW, measure);
    tree
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn key(page: &mut Storage, at: Key, list_key: ListKey, shift: bool) -> Handled {
    let mods = KeyMods { shift, ctrl: false };
    page.handle_event(&UiEvent::Key(at, list_key, mods), Instant::now())
}

/// The analysed row of the entry named `name`.
fn row_named(page: &Storage, name: &str) -> usize {
    let at = page.analysed().names.iter().position(|shown| shown == name);
    assert!(at.is_some(), "{name} is listed");
    at.unwrap_or_default()
}

fn mark(page: &mut Storage, name: &str) {
    let at = row_named(page, name);
    page.choose_row(at);
    let handled = page.handle_event(&UiEvent::Activate(usage_key()), Instant::now());
    assert_eq!(handled, Handled::Yes, "Space marks {name}");
}

/// A folder with two identical files, an empty folder and a lone file.
fn sample(name: &str) -> Scratch {
    let scratch = Scratch::new(name);
    scratch.file("copies/one.bin", &[7; 9000]);
    scratch.file("copies/two.bin", &[7; 9000]);
    scratch.file("lone.txt", b"alone");
    scratch.folder("hollow");
    scratch
}

#[test]
fn locations_list_with_fill_meters() {
    let (mut page, _, rx) = page();
    page.open();
    assert_eq!(page.mode(), Mode::Locations);
    // The real read answers under the page's generation; the test swaps the
    // machine's mounts for a fixed list under the same generation.
    let answer = rx.recv_timeout(Duration::from_secs(10));
    assert!(
        matches!(answer, Ok(Msg::Locations { .. })),
        "the locations read answered {answer:?}"
    );
    let Ok(Msg::Locations { generation, .. }) = answer else {
        return;
    };
    const GIB: u64 = 1 << 30;
    let found = vec![
        Location {
            name: String::new(),
            path: PathBuf::from("/"),
            kind: LocationKind::System,
            used: 250 * GIB,
            total: 1000 * GIB,
            readable: true,
        },
        Location {
            name: String::new(),
            path: PathBuf::from("/home"),
            kind: LocationKind::Home,
            used: 500 * GIB,
            total: 1000 * GIB,
            readable: true,
        },
        Location {
            name: "PSSD T7".to_owned(),
            path: PathBuf::from("/mnt/t7"),
            kind: LocationKind::Disk,
            used: 900 * GIB,
            total: 1000 * GIB,
            readable: true,
        },
    ];
    assert!(page.apply(Msg::Locations { generation, found }));
    let shown = words(&page);
    for word in [
        "Sistema",
        "Inicio",
        "PSSD T7",
        "/mnt/t7",
        "250,0 GiB de 1000,0 GiB",
    ] {
        assert!(shown.iter().any(|text| text == word), "{word} in {shown:?}");
    }
    assert_eq!(
        page.locations().iter().map(share).collect::<Vec<_>>(),
        [0.25, 0.5, 0.9]
    );
    // A row is as wide as the card, so the usage words at its right show.
    let laid = laid_out(built(|cx| page.view(cx)));
    let (page_width, _) =
        crate::processes::table::page_area(&celestina_paint::Theme::dark(), WINDOW);
    let row = rect_of(&laid, super::locations::row_key(0));
    assert!(
        row.x + row.w <= page_width,
        "the row ends at {} past the page's {page_width}",
        row.x + row.w
    );
    // Each row's meter: a track and a fill of the share of the track.
    let view = built(|cx| page.view(cx));
    let meter = find(&view, Key::indexed("hematita-storage-location-cell", 2 * 8));
    assert!(
        matches!(meter.map(|meter| &meter.kind), Some(ViewKind::Draw { .. })),
        "the third row has a meter"
    );
    let Some(ViewKind::Draw { parts, .. }) = meter.map(|meter| &meter.kind) else {
        return;
    };
    let width = |part: &celestina_ui::DrawPart| match &part.shape {
        celestina_ui::DrawShape::Fill { rect, .. } => rect.w,
        _ => 0.0,
    };
    assert_eq!(parts.len(), 2);
    assert!((width(&parts[1]) / width(&parts[0]) - 0.9).abs() < 1e-4);
    // An older read that lands late is dropped.
    assert!(!page.apply(Msg::Locations {
        generation: generation.wrapping_sub(1),
        found: Vec::new(),
    }));
    assert_eq!(page.locations().len(), 3);
}

#[test]
fn backspace_goes_up_one_folder() {
    let scratch = Scratch::new("up");
    scratch.folder("outer/inner");
    let (mut page, _, rx) = page();
    browsing(&mut page, &rx, &scratch.0);
    assert_eq!(page.entries().len(), 1);
    assert!(page.enter(0), "outer is a folder");
    pump(&mut page, &rx, |page| !page.entries().is_empty());
    assert_eq!(page.stack().len(), 2);
    assert_eq!(page.stack()[1], scratch.0.join("outer"));

    let handled = key(&mut page, folder_key(), ListKey::Backspace, false);
    assert_eq!(handled, Handled::Focus(folder_key()));
    assert_eq!(page.stack(), std::slice::from_ref(&scratch.0));
    assert_eq!(page.mode(), Mode::Browsing);
    // From the location's root, Backspace goes back to the locations.
    key(&mut page, folder_key(), ListKey::Backspace, false);
    assert_eq!(page.mode(), Mode::Locations);
}

#[test]
fn scan_shows_progress_and_cancel_stops_it() {
    let scratch = sample("scan");
    let (mut page, recorder, rx) = page();
    browsing(&mut page, &rx, &scratch.0);
    page.scan_here();
    assert_eq!(page.mode(), Mode::Scanning);
    let generation = page.generation;
    assert!(page.apply(Msg::Analysis(AnalysisEvent::Progress {
        generation,
        progress: hematita_core::usage::walk::Progress {
            files: 184_302,
            bytes: 412 << 30,
            current: scratch.0.join("copies"),
        },
    })));
    let shown = words(&page);
    assert!(
        shown
            .iter()
            .any(|text| text == "184.302 archivos · 412,0 GiB"),
        "{shown:?}"
    );
    assert!(shown.iter().any(|text| text == "Cancelar"));

    let handled = page.handle_event(&UiEvent::Click(cancel_scan_key()), Instant::now());
    assert_eq!(handled, Handled::Focus(folder_key()));
    assert_eq!(page.mode(), Mode::Browsing);
    // Whatever the stopped walk still sends is of an older generation.
    let deadline = Instant::now() + Duration::from_millis(500);
    while let Ok(msg) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        if let Msg::Analysis(_) = msg {
            assert!(!page.apply(msg), "a cancelled scan's answer is dropped");
        } else {
            page.apply(msg);
        }
    }
    assert_eq!(page.mode(), Mode::Browsing);
    assert!(recorder.requests().is_empty());
}

#[test]
fn the_bar_loses_no_control_at_720() {
    let scratch = sample("narrow-bar");
    let (mut page, _, rx) = page();
    analysed(&mut page, &rx, &scratch.0);
    let window = (720.0, 600.0);
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        size: window,
        ..surface_look(&theme)
    };
    let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx| page.view(cx));
    let mut laid = Tree::new(false, &theme);
    laid.apply(view, Instant::now());
    laid.layout_measured(window, measure);
    let side = theme.control.capsule_height;
    let keys = [
        duplicates_filter_key(),
        empty_filter_key(),
        scan_key(),
        open_key(),
        trash_key(),
        delete_key(),
        details_key(),
    ];
    let mut edge = f32::MIN;
    for key in keys {
        let rect = rect_of(&laid, key);
        assert!(
            rect.w >= side - 0.5 && rect.h >= side - 0.5,
            "{key:?} {rect:?}"
        );
        assert!(
            rect.x >= edge - 0.5,
            "{key:?} overlaps the one before: {rect:?}"
        );
        assert!(rect.x + rect.w <= window.0, "{key:?} is cut: {rect:?}");
        edge = rect.x + rect.w + theme.spacing.sm;
    }
    let root = rect_of(&laid, crumb_root_key());
    let first = rect_of(&laid, keys[0]);
    assert!(root.x + root.w <= first.x, "the crumbs overlap the tail");
}

#[test]
fn the_analysis_splits_42_58() {
    let scratch = sample("split");
    let (mut page, _, rx) = page();
    analysed(&mut page, &rx, &scratch.0);
    let tree = laid_out(built(|cx| page.view(cx)));
    let list = rect_of(&tree, Key::indexed("hematita-storage-analysed", 0));
    let map = rect_of(&tree, map_key());
    let room = list.w + map.w;
    assert!(
        (list.w / room - LIST_SHARE).abs() < 0.005,
        "list {list:?} map {map:?}"
    );
    assert!((map.w / room - (1.0 - LIST_SHARE)).abs() < 0.005);
    assert!(map.x >= list.x + list.w, "the map sits right of the list");
    assert!((list.h - map.h).abs() < 0.5, "both take the body's height");
    // Every entry has a row, biggest first, and a tile.
    assert_eq!(page.row_count(), 3);
    assert_eq!(page.analysed().names[0], "copies");
    assert_eq!(page.tiles().len(), 2, "the empty folder takes no area");
}

#[test]
fn duplicate_and_empty_filters() {
    let scratch = sample("filters");
    let (mut page, _, rx) = page();
    analysed(&mut page, &rx, &scratch.0);

    page.handle_event(&UiEvent::Click(duplicates_filter_key()), Instant::now());
    assert_eq!(page.filters(), (true, false));
    let rows = page.duplicate_rows();
    assert!(
        matches!(
            rows.first(),
            Some(DupRow::Header {
                count: 2,
                verified: false,
                ..
            })
        ),
        "{rows:?}"
    );
    let members: Vec<&str> = rows
        .iter()
        .filter_map(|row| match row {
            DupRow::Member { name, .. } => Some(name.as_str()),
            DupRow::Header { .. } => None,
        })
        .collect();
    assert_eq!(members.len(), 2);
    assert!(members.contains(&"one.bin") && members.contains(&"two.bin"));
    let header = format!("2 copias · {}", size_text(9000.0));
    assert!(
        words(&page).contains(&header),
        "{header} in {:?}",
        words(&page)
    );
    // The map still shows the whole folder, the entries the filter left out
    // dimmed.
    assert!(page.tiles().iter().any(|tile| tile.dimmed));

    page.handle_event(&UiEvent::Click(duplicates_filter_key()), Instant::now());
    page.handle_event(&UiEvent::Click(empty_filter_key()), Instant::now());
    assert_eq!(page.filters(), (false, true));
    assert_eq!(page.analysed().names, ["hollow"]);
    // Off again: everything.
    page.handle_event(&UiEvent::Click(empty_filter_key()), Instant::now());
    assert_eq!(page.row_count(), 3);
}

#[test]
fn space_marks_and_delete_trashes_the_marked() {
    let scratch = sample("trash");
    let (mut page, recorder, rx) = page();
    analysed(&mut page, &rx, &scratch.0);

    // Nothing marked: Delete does nothing.
    let at = row_named(&page, "lone.txt");
    page.choose_row(at);
    assert_eq!(
        key(&mut page, usage_key(), ListKey::Delete, false),
        Handled::No
    );
    assert!(recorder.requests().is_empty());

    mark(&mut page, "lone.txt");
    assert_eq!(page.selection().len(), 1);
    assert!(page.usage_rows()[at].marked);
    assert!(words(&page)
        .iter()
        .any(|text| text.starts_with("1 seleccionados")));
    // Space again takes the mark off; once more puts it back.
    mark(&mut page, "lone.txt");
    assert!(page.selection().is_empty());
    mark(&mut page, "lone.txt");

    // One marked entry goes at once: the trash keeps it.
    assert_eq!(
        key(&mut page, usage_key(), ListKey::Delete, false),
        Handled::Yes
    );
    assert!(page.dialog().is_none());
    assert_eq!(
        recorder.requests(),
        [Request::Trash {
            paths: vec![scratch.0.join("lone.txt")]
        }]
    );
    pump(&mut page, &rx, |page| page.outcome().is_some());
    assert!(
        !page.analysed().names.iter().any(|name| name == "lone.txt"),
        "pruned"
    );
    assert!(
        scratch.0.join("lone.txt").exists(),
        "fake mode touched nothing"
    );

    // Two marked entries are asked first.
    mark(&mut page, "copies");
    mark(&mut page, "hollow");
    key(&mut page, usage_key(), ListKey::Delete, false);
    let dialog = page.dialog().copied();
    assert!(matches!(
        dialog,
        Some(super::Dialog {
            kind: ActionKind::Trash,
            count: 2,
            ..
        })
    ));
    assert_eq!(recorder.requests().len(), 1, "nothing sent while asking");
    page.handle_event(&UiEvent::Click(confirm_key()), Instant::now());
    assert!(matches!(
        recorder.requests().last(),
        Some(Request::Trash { paths }) if paths.len() == 2
    ));
}

#[test]
fn delete_in_the_search_field_edits_text() {
    // The toolkit's text field takes Delete as an edit: no list key reaches
    // the page from a focused field.
    let field_key = Key::named("hematita-storage-test-field");
    let field = FieldId(0x6999);
    let theme = Theme::dark();
    let mut tree = Tree::new(true, &theme);
    let view = ControlSurface::new().build(&surface_look(&theme), &tree, Instant::now(), |cx| {
        celestina_app::controls::text_field(field_key, field, "", None, true, cx)
    });
    tree.apply(view, Instant::now());
    tree.layout_measured(WINDOW, measure);
    let mut interaction = Interaction::new();
    assert!(interaction.focus_key(&mut tree, field_key));
    let press = |keysym: u32, utf8: Option<&str>, shift: bool| InputEvent::Key {
        keysym,
        code: 0,
        utf8: utf8.map(str::to_owned),
        modifiers: Modifiers {
            shift,
            ..Modifiers::default()
        },
        pressed: true,
        serial: 1,
    };
    const XKB_KEY_A: u32 = 0x61;
    const XKB_KEY_HOME: u32 = 0xff50;
    const XKB_KEY_DELETE: u32 = 0xffff;
    let mut events = Vec::new();
    for _ in 0..3 {
        events.extend(interaction.key(&mut tree, &press(XKB_KEY_A, Some("a"), false)));
    }
    events.extend(interaction.key(&mut tree, &press(XKB_KEY_HOME, None, false)));
    let deleting = [
        interaction.key(&mut tree, &press(XKB_KEY_DELETE, None, false)),
        interaction.key(&mut tree, &press(XKB_KEY_DELETE, None, true)),
    ];
    for events in &deleting {
        assert_eq!(
            events,
            &[UiEvent::FieldChanged(field)],
            "an edit, no list key"
        );
    }
    assert_eq!(
        tree.field(field).map(|f| f.text().to_owned()).as_deref(),
        Some("a")
    );

    // And on the page, with an entry marked, Delete and Shift+Delete on any
    // node but a list or the map (a field, a crumb) trash nothing and ask
    // nothing.
    let scratch = sample("field");
    let (mut page, recorder, rx) = page();
    analysed(&mut page, &rx, &scratch.0);
    mark(&mut page, "lone.txt");
    for node in [field_key, crumb_key(0)] {
        for shift in [false, true] {
            for event in deleting.iter().flatten() {
                assert_eq!(page.handle_event(event, Instant::now()), Handled::No);
            }
            assert_eq!(key(&mut page, node, ListKey::Delete, shift), Handled::No);
        }
    }
    assert!(page.dialog().is_none());
    assert!(recorder.requests().is_empty());
}

#[test]
fn shift_delete_always_opens_the_dialog() {
    let scratch = sample("shift");
    let (mut page, recorder, rx) = page();
    analysed(&mut page, &rx, &scratch.0);

    // Nothing marked: no dialog.
    page.choose_row(row_named(&page, "lone.txt"));
    assert_eq!(
        key(&mut page, usage_key(), ListKey::Delete, true),
        Handled::No
    );
    assert!(page.dialog().is_none());

    // One marked entry, which plain Delete would trash at once: Shift+Delete
    // asks, on the list and on the map alike.
    mark(&mut page, "lone.txt");
    assert_eq!(
        key(&mut page, usage_key(), ListKey::Delete, true),
        Handled::Yes
    );
    assert!(matches!(
        page.dialog(),
        Some(super::Dialog {
            kind: ActionKind::Delete,
            count: 1,
            ..
        })
    ));
    assert!(recorder.requests().is_empty(), "the dialog sends nothing");
    let question = {
        let mut out = Vec::new();
        assert!(page.dialog().is_some(), "a dialog");
        texts(
            &built(|cx| page.dialog_view(cx).unwrap_or_else(|| page.view(cx))),
            &mut out,
        );
        out
    };
    let asked = crate::copy::storage::delete_question(1, "");
    let asked = asked.split(" (").next().unwrap_or_default();
    assert!(question.iter().any(|text| text.starts_with(asked)));
    assert!(question.iter().any(|text| text == "Borrar"));
    // Escape closes it with nothing done.
    assert!(page.cancel_dialog());
    let tile = super::analysis::tile_key(Ids::Node(page.selection()[0]));
    assert_eq!(key(&mut page, tile, ListKey::Delete, true), Handled::Yes);
    assert!(page.dialog().is_some());
    page.cancel_dialog();
    assert!(recorder.requests().is_empty());

    // A selection changed after the question (by a pruning, say: the dialog
    // holds the keyboard) is refused at the answer.
    page.request_delete();
    let copies = page.row_ids(row_named(&page, "copies"));
    assert!(matches!(copies, Some(Ids::Node(_))), "copies is a node");
    let Some(Ids::Node(copies)) = copies else {
        return;
    };
    assert!(page.toggle_mark(copies));
    assert_eq!(
        page.handle_event(&UiEvent::Click(confirm_key()), Instant::now()),
        Handled::No
    );
    assert!(recorder.requests().is_empty());
    assert_eq!(page.outcome().map(|outcome| outcome.token), Some("refused"));

    // Confirmed: the deletion runs, bounded by the scanned folder.
    page.request_delete();
    page.handle_event(&UiEvent::Click(confirm_key()), Instant::now());
    assert!(matches!(
        recorder.requests().as_slice(),
        [Request::Delete { paths, within }] if paths.len() == 2 && *within == page.session().tree.as_ref().map(|t| t.path.clone()).unwrap_or_default()
    ));
    assert!(
        scratch.0.join("lone.txt").exists(),
        "fake mode touched nothing"
    );
}

#[test]
fn a_folder_argument_opens_storage_on_it() {
    let scratch = Scratch::new("argument");
    scratch.folder("inside");
    let args = Args::parse([scratch.0.clone().into_os_string()]);
    assert_eq!(
        args.as_ref().map(|args| args.folder.clone()),
        Ok(Some(scratch.0.clone()))
    );
    assert!(Args::parse(["a", "b"]).is_err(), "one folder at most");

    let mut app = Hematita::new(FakeMode::Fake);
    assert!(app.open_folder(scratch.0.clone()));
    assert_eq!(app.section(), Section::Storage);
    let mut shown = Vec::new();
    texts(&built(|cx| app.view(cx)), &mut shown);
    let name = scratch.0.to_string_lossy().into_owned();
    assert!(shown.contains(&"Almacenamiento".to_owned()), "{shown:?}");
    // The root crumb is the whole path, cut to the crumb's width.
    assert!(
        shown
            .iter()
            .any(|text| text.len() > 8 && name.starts_with(text.trim_end_matches('…'))),
        "the crumb names the folder: {shown:?}"
    );
    // A file is no folder: ignored.
    assert!(!app.open_folder(scratch.0.join("missing.txt")));
}

#[test]
fn a_second_launch_with_a_folder_hands_it_over() {
    let scratch = Scratch::new("handoff");
    let raise = celestina_app::activation::Handoff::new();
    let (tx, rx) = mpsc::channel();
    raise.connect(move |message| {
        let _ = tx.send(message);
    });
    let served = activation::served(&raise);
    served.open(vec![scratch.0.clone(), PathBuf::from("/ignored")]);
    served.activate();
    let posted = rx.recv_timeout(Duration::from_secs(1));
    assert!(
        matches!(posted, Ok(Message::Open(_))),
        "the hand-off posted {posted:?}"
    );
    let Ok(Message::Open(folder)) = posted else {
        return;
    };
    assert_eq!(folder, scratch.0);
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(1)),
        Ok(Message::Activate)
    ));

    let mut app = Hematita::new(FakeMode::Fake);
    assert_eq!(app.section(), Section::Performance);
    assert!(app.open_folder(folder));
    assert_eq!(app.section(), Section::Storage);
}

#[test]
fn right_and_a_double_click_enter_a_folder() {
    let scratch = Scratch::new("enter");
    scratch.file("deep/a.bin", &[1; 4096]);
    scratch.file("top.bin", &[1; 100]);
    let (mut page, _, rx) = page();
    analysed(&mut page, &rx, &scratch.0);
    let at = row_named(&page, "deep");
    page.choose_row(at);
    assert_eq!(
        key(&mut page, usage_key(), ListKey::Right, false),
        Handled::Focus(usage_key())
    );
    assert_eq!(page.analysed().names, ["a.bin"]);
    assert_eq!(page.crumbs().last().map(String::as_str), Some("deep"));
    key(&mut page, usage_key(), ListKey::Backspace, false);
    assert_eq!(page.row_count(), 2);
    // A double click on the row enters too.
    let row = row_key(page.row_ids(row_named(&page, "deep")).unwrap_or(Ids::More));
    let now = Instant::now();
    page.handle_event(&UiEvent::Click(row), now);
    page.handle_event(&UiEvent::Click(row), now + Duration::from_millis(100));
    assert_eq!(page.analysed().names, ["a.bin"]);
}

#[test]
fn every_icon_control_of_the_storage_page_has_a_label() {
    let scratch = sample("labels");
    let (mut page, _, rx) = page();
    let check = |page: &Storage, when: &str| {
        let bare = celestina_app::controls::icon_labels(&built(|cx| page.view(cx))).unlabelled;
        assert!(
            bare.is_empty(),
            "{when}: icon controls with no label: {bare:?}"
        );
    };
    check(&page, "locations");
    browsing(&mut page, &rx, &scratch.0);
    check(&page, "browsing");
    page.scan_here();
    check(&page, "scanning");
    pump(&mut page, &rx, |page| page.mode() == Mode::Analysed);
    check(&page, "analysed");
    page.handle_event(&UiEvent::Click(duplicates_filter_key()), Instant::now());
    check(&page, "duplicates");
}

#[test]
fn the_filters_are_hover_only_until_there_is_an_analysis() {
    let scratch = sample("filters-off");
    let (mut page, _, rx) = page();
    browsing(&mut page, &rx, &scratch.0);
    let view = built(|cx| page.view(cx));
    let node = |view: &View, key: Key| -> Option<(bool, bool)> {
        fn find(view: &View, key: Key) -> Option<(bool, bool)> {
            if view.key == key {
                return Some((view.interactive, view.hover_only));
            }
            view.children.iter().find_map(|child| find(child, key))
        }
        find(view, key)
    };
    assert_eq!(node(&view, duplicates_filter_key()), Some((false, true)));
    assert_eq!(node(&view, empty_filter_key()), Some((false, true)));
    // The details switch does nothing before an analysis either.
    assert_eq!(node(&view, super::details_key()), Some((false, true)));
    pump_scan(&mut page, &rx);
    let view = built(|cx| page.view(cx));
    assert_eq!(node(&view, duplicates_filter_key()), Some((true, false)));
    assert_eq!(node(&view, super::details_key()), Some((true, false)));
}

fn pump_scan(page: &mut Storage, rx: &mpsc::Receiver<Msg>) {
    page.scan_here();
    pump(page, rx, |page| page.mode() == Mode::Analysed);
}

#[test]
fn each_mode_has_a_body_with_a_root_key_of_its_own() {
    // What swaps with a fade and a blur is a node whose key is new, so the
    // four bodies must not share one.
    let body_keys = |page: &Storage| {
        let view = built(|cx| page.view(cx));
        view.children
            .iter()
            .map(|child| child.key)
            .collect::<Vec<_>>()
    };
    let (mut page, _recorder, rx) = page();
    let scratch = sample("swap");
    let locations = body_keys(&page);
    browsing(&mut page, &rx, &scratch.0);
    let folder = body_keys(&page);
    analysed(&mut page, &rx, &scratch.0);
    let analysed = body_keys(&page);
    for (one, other) in [
        (&locations, &folder),
        (&folder, &analysed),
        (&locations, &analysed),
    ] {
        let shared = one.iter().filter(|key| other.contains(key)).count();
        assert!(
            shared <= 1,
            "only the bar is the same: {shared} keys shared"
        );
    }
}

/// Storage at its locations, browsing a folder, analysing it and asking
/// before a deletion, for the window's fit test; the guard removes the
/// folder when dropped.
pub(crate) fn fit_pages() -> (Vec<(&'static str, Storage)>, impl Sized) {
    let scratch = sample("fit");
    let (locations, _, _) = page();
    let (mut browse, _, rx) = page();
    browsing(&mut browse, &rx, &scratch.0);
    let (mut analysis, _, rx) = page();
    analysed(&mut analysis, &rx, &scratch.0);
    let (mut asking, _, rx) = page();
    analysed(&mut asking, &rx, &scratch.0);
    mark(&mut asking, "lone.txt");
    asking.request_delete();
    let pages = vec![
        ("storage-locations", locations),
        ("storage-browse", browse),
        ("storage-analysis", analysis),
        ("storage-delete", asking),
    ];
    (pages, scratch)
}

#[test]
fn the_storage_dialogs_have_a_title() {
    let scratch = sample("titles");
    let (mut page, _, rx) = page();
    analysed(&mut page, &rx, &scratch.0);
    mark(&mut page, "copies");
    mark(&mut page, "lone.txt");
    for asked in [Storage::request_trash, Storage::request_delete] {
        assert!(asked(&mut page));
        let title = crate::tests::title_of(&page);
        assert!(
            title.starts_with('\u{bf}') && title.ends_with('?'),
            "{title:?}"
        );
        assert!(page.cancel_dialog());
    }
}

#[test]
fn a_right_press_offers_the_rows_own_actions() {
    let scratch = sample("menu");
    let (mut page, recorder, rx) = page();
    analysed(&mut page, &rx, &scratch.0);
    let at = row_named(&page, "lone.txt");
    let row = page.usage_rows()[at].key;
    page.handle_event(&UiEvent::HoverChanged(row, true), Instant::now());
    let labels = |items: Option<Vec<celestina_app::MenuItem>>| {
        items
            .unwrap_or_default()
            .into_iter()
            .map(|item| item.label)
            .collect::<Vec<_>>()
    };
    // Unmarked, the row has its mark and nothing that acts on the marks.
    assert_eq!(
        labels(page.context(super::usage_menu_key())),
        [crate::copy::storage::MARK]
    );
    assert!(page.pick(0));
    assert_eq!(
        labels(page.context(super::usage_menu_key())),
        [
            crate::copy::storage::UNMARK,
            crate::copy::labels::OPEN,
            crate::copy::labels::TRASH,
            crate::copy::labels::DELETE,
        ]
    );
    assert!(page.pick(3));
    assert!(page.dialog().is_some(), "deleting still asks");
    assert!(recorder.requests().is_empty());
}
