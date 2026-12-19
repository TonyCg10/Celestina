// language-contract: allow-non-english
// The tests read the Spanish sheet copy the person reads.

//! The quick look, the embedded editor, the folder usage and the phone's
//! dialog through the app: on temporary folders, with inline workers and an
//! editor map standing in for the tree's editors.

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use celestina_app::{
    controls::testing::{laid_out, texts},
    ControlSurface, SurfaceLook, UiEvent, View, ViewCx,
};
use celestina_paint::Theme;
use celestina_ui::{EditorId, TextEditor, Tree};

use crate::{
    app::Siderita,
    devices::Device,
    dialogs::{properties, Dialog},
    editor::{self, EDITOR_ID},
    navigation,
    quicklook::{usage, Preview, QuickKey, Step},
    window::Location,
};

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(label: &str) -> Temp {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!(
        "siderita-quick-{label}-{}-{nanos}",
        std::process::id()
    ));
    assert!(fs::create_dir_all(&dir).is_ok());
    Temp(dir)
}

fn started(dir: &std::path::Path) -> Siderita {
    let now = Instant::now();
    let mut app = Siderita::detached(dir.to_path_buf());
    app.start(now);
    app.pump(now);
    let _ = app.take_effects();
    app
}

/// Every text the open sheet draws.
fn sheet_texts(app: &Siderita) -> Vec<String> {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (1120.0, 720.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let mut open = true;
    let view: View =
        ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
            app.sheet_view(cx).unwrap_or_else(|| {
                open = false;
                celestina_ui::view::col(celestina_ui::Key::named("no-sheet"))
            })
        });
    assert!(open, "a sheet is open");
    let _ = laid_out(view.clone(), (1120.0, 720.0));
    let mut out = Vec::new();
    texts(&view, &mut out);
    out
}

fn editors() -> HashMap<EditorId, TextEditor> {
    HashMap::new()
}

#[test]
fn space_opens_the_sheet_and_arrows_step() {
    let temp = scratch("space");
    for name in ["a.txt", "b.txt", "c.txt"] {
        assert!(fs::write(temp.0.join(name), b"x").is_ok());
    }
    let mut app = started(&temp.0);
    let now = Instant::now();

    // A plain Space is no shortcut: the host would take the space typed in
    // the rename and path fields before they see it.
    assert!(!navigation::shortcuts().iter().any(|s| s.keysym == 0x20));

    assert!(app.open_quick_look());
    let name = |app: &Siderita| {
        app.quick_look().and_then(|q| {
            q.current()
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
    };
    assert_eq!(name(&app).as_deref(), Some("a.txt"));
    assert_eq!(app.quick_key(QuickKey::Next, now), Step::Moved);
    assert_eq!(name(&app).as_deref(), Some("b.txt"));
    assert_eq!(app.quick_key(QuickKey::Next, now), Step::Moved);
    assert_eq!(app.quick_key(QuickKey::Next, now), Step::None, "clamped");
    assert_eq!(name(&app).as_deref(), Some("c.txt"));
    assert_eq!(app.quick_key(QuickKey::Previous, now), Step::Moved);
    assert_eq!(name(&app).as_deref(), Some("b.txt"));

    assert_eq!(app.quick_key(QuickKey::Space, now), Step::Close);
    assert!(app.quick_look().is_none());
}

#[test]
fn space_opens_quick_look_outside_fields() {
    let temp = scratch("space-key");
    assert!(fs::write(temp.0.join("a.txt"), b"x").is_ok());
    let mut app = started(&temp.0);
    let on_list = UiEvent::Activate(crate::window::views::list_key());
    let enter = Some(0xff0d);
    let space = Some(0x20);

    // Enter stays the list's own, and a field that has the focus keeps Space.
    assert!(!app.space_quick(&on_list, enter, false));
    assert!(!app.space_quick(&on_list, space, true));
    assert!(app.quick_look().is_none());

    assert!(app.space_quick(&on_list, space, false));
    assert!(app.quick_look().is_some());
}

#[test]
fn enter_and_arrows_follow_qt() {
    use crate::app::quick::activate_key;
    // Enter opens the entry, Ctrl+Enter goes to it, Space closes.
    assert_eq!(activate_key(Some((0xff0d, false))), QuickKey::Enter);
    assert_eq!(activate_key(Some((0xff0d, true))), QuickKey::CtrlEnter);
    assert_eq!(activate_key(Some((0x20, false))), QuickKey::Space);
    assert_eq!(activate_key(None), QuickKey::Space);

    // Stepping moves the selection of the window with the sheet.
    let temp = scratch("follow");
    for name in ["a.txt", "b.txt"] {
        assert!(fs::write(temp.0.join(name), b"x").is_ok());
    }
    let mut app = started(&temp.0);
    assert!(app.open_quick_look());
    assert_eq!(app.quick_key(QuickKey::Next, Instant::now()), Step::Moved);
    assert!(app.window().selected.contains(&temp.0.join("b.txt")));
    assert_eq!(app.window().selected.len(), 1);
}

#[test]
fn main_window_shortcuts_match_qt() {
    use crate::navigation::{self as nav};
    let keys = nav::shortcuts();
    let has = |id: u16, keysym: u32, ctrl: bool, alt: bool| {
        keys.iter()
            .any(|s| s.id == id && s.keysym == keysym && s.ctrl == ctrl && s.alt == alt)
    };
    assert!(has(nav::RENAME, 0xffbf, false, false));
    assert!(has(nav::REFRESH, 0xffc2, false, false));
    assert!(has(nav::PICK_HIDDEN, 'h' as u32, true, false));
    assert!(has(nav::SELECT_ALL, 'a' as u32, true, false));
    assert!(has(nav::PICK_SEARCH, 'f' as u32, true, false));
    assert!(has(nav::EDIT_PATH, 'l' as u32, true, false));
    for (id, key) in [
        (nav::COPY, 'c'),
        (nav::CUT, 'x'),
        (nav::PASTE, 'v'),
        (nav::UNDO, 'z'),
    ] {
        assert!(has(id, key as u32, true, false));
    }
    assert!(has(nav::BACK, 0xff51, false, true));
    assert!(has(nav::FORWARD, 0xff53, false, true));
    assert!(has(nav::UP, 0xff52, false, true));

    let temp = scratch("shortcuts");
    assert!(fs::write(temp.0.join(".oculto"), b"x").is_ok());
    let mut app = started(&temp.0);
    let now = Instant::now();
    let hidden = app.window().show_hidden;
    app.shortcut_pressed(nav::PICK_HIDDEN, now);
    assert_eq!(app.window().show_hidden, !hidden);
    app.shortcut_pressed(nav::PICK_SEARCH, now);
    assert!(app.window().search.expanded);
    assert_eq!(
        app.take_effects().focus,
        Some(crate::window::bar::search_field_key())
    );
    // F5 reads the folder again: a file made since shows after the scan.
    assert!(fs::write(temp.0.join("nuevo.txt"), b"x").is_ok());
    app.shortcut_pressed(nav::REFRESH, now);
    app.pump(now);
    assert!(app
        .window()
        .listed()
        .iter()
        .any(|e| e.path.ends_with("nuevo.txt")));
}

#[test]
fn media_files_open_the_stage_and_closing_frees_the_player(
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("media");
    assert!(fs::write(temp.0.join("a.mp3"), b"not sound").is_ok());
    assert!(fs::write(temp.0.join("b.png"), b"not a picture").is_ok());
    let mut app = started(&temp.0);
    let now = Instant::now();

    assert!(app.open_quick_look());
    // This window has no engine: the track says so and shows no transport.
    let Some(Preview::Media(track)) = app.quick_look().map(|q| &q.preview) else {
        return Err("a track opens as media".into());
    };
    assert!(track.timed());
    assert!(track.failure().is_some());
    assert!(app.quick_look().and_then(|q| q.want()).is_some());

    assert_eq!(app.quick_key(QuickKey::Next, now), Step::Moved);
    let Some(Preview::Media(still)) = app.quick_look().map(|q| &q.preview) else {
        return Err("a picture opens as media".into());
    };
    assert!(!still.timed());
    assert!(sheet_texts(&app).iter().any(|t| t == "b.png"));

    assert_eq!(app.quick_key(QuickKey::Space, now), Step::Close);
    assert!(app.quick_look().is_none());
    Ok(())
}

#[test]
fn text_shows_a_sample_with_a_gutter() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("text");
    assert!(fs::write(temp.0.join("nota.txt"), "uno\ndos\ntres\n").is_ok());
    assert!(fs::write(temp.0.join("raro.bin"), [0u8, 1, 2, 3]).is_ok());
    let mut app = started(&temp.0);
    let now = Instant::now();

    assert!(app.open_quick_look());
    assert!(matches!(
        app.quick_look().map(|q| &q.preview),
        Some(Preview::Loading)
    ));
    app.pump(now);
    let Some(Preview::Text(sample)) = app.quick_look().map(|q| &q.preview) else {
        return Err("a text sample".into());
    };
    assert_eq!(sample.lines(), ["uno", "dos", "tres"]);
    let shown = sheet_texts(&app);
    for wanted in ["nota.txt", "1", "2", "3", "uno", "dos", "tres", "Editar"] {
        assert!(
            shown.iter().any(|t| t.trim() == wanted),
            "{wanted} in {shown:?}"
        );
    }

    // A binary file has no preview.
    assert_eq!(app.quick_key(QuickKey::Next, now), Step::Moved);
    app.pump(now);
    assert!(matches!(
        app.quick_look().map(|q| &q.preview),
        Some(Preview::None)
    ));
    assert!(sheet_texts(&app).iter().any(|t| t == "Sin vista previa"));
    Ok(())
}

#[test]
fn edit_opens_the_embedded_editor() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("edit");
    assert!(fs::write(temp.0.join("nota.txt"), "hola\nmundo\n").is_ok());
    let mut app = started(&temp.0);
    let now = Instant::now();
    let mut map = editors();

    assert!(app.open_quick_look());
    app.pump(now);
    app.edit_current(&mut map);
    assert!(
        app.quick_look().is_none(),
        "the sheet gives way to the editor"
    );
    assert!(app.embedded().is_some());
    app.pump_editor(&mut map, Duration::from_secs(5));
    let doc = app.embedded().ok_or("the editor is open")?;
    assert!(doc.state().active);
    assert!(!doc.state().dirty);
    let editor = map.get(&EDITOR_ID).ok_or("an editor")?;
    assert_eq!(editor.line(0), "hola");
    assert_eq!(editor.line(1), "mundo");
    Ok(())
}

#[test]
fn closing_a_dirty_editor_asks() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("dirty");
    assert!(fs::write(temp.0.join("nota.txt"), "hola\n").is_ok());
    let mut app = started(&temp.0);
    let now = Instant::now();
    let mut map = editors();

    assert!(app.open_quick_look());
    app.pump(now);
    app.edit_current(&mut map);
    app.pump_editor(&mut map, Duration::from_secs(5));

    // Typing marks it dirty; Esc then asks instead of closing.
    assert!(map.get_mut(&EDITOR_ID).ok_or("an editor")?.insert("¡"));
    assert!(app.editor_event(&UiEvent::EditorChanged(EDITOR_ID), &mut map));
    assert!(app.embedded().ok_or("open")?.state().dirty);
    assert!(app.sheet_dismissed(&mut map));
    let doc = app.embedded().ok_or("still open")?;
    assert!(doc.state().close_prompt);

    // Cancel keeps it; discarding closes it and leaves the file alone.
    assert!(app.editor_event(&UiEvent::Click(editor::prompt_cancel_key()), &mut map));
    assert!(!app.embedded().ok_or("open")?.state().close_prompt);
    assert!(app.sheet_dismissed(&mut map));
    assert!(app.editor_event(&UiEvent::Click(editor::prompt_discard_key()), &mut map));
    app.pump_editor(&mut map, Duration::from_secs(1));
    assert!(app.embedded().is_none());
    assert_eq!(
        fs::read_to_string(temp.0.join("nota.txt")).ok().as_deref(),
        Some("hola\n")
    );
    Ok(())
}

#[test]
fn folder_usage_scans_and_stops_on_leave() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("usage");
    let top = temp.0.join("top");
    assert!(fs::create_dir_all(top.join("inner")).is_ok());
    assert!(fs::write(top.join("inner/dato.bin"), vec![7u8; 4096]).is_ok());
    let mut app = started(&temp.0);
    let now = Instant::now();

    assert!(app.open_quick_look());
    assert!(app.usage().owned_by(usage::QUICKLOOK));
    app.pump(now);
    assert_eq!(app.usage().mode, usage::Mode::Analysed);
    assert!(!app.usage().rows().is_empty());
    assert!(sheet_texts(&app).iter().any(|t| t.contains("inner")));

    // Leaving the sheet stops what is running: a second scan, closed before
    // its answer lands, is cancelled and its answer ignored.
    app.close_quick_look();
    assert!(!app.usage().owned_by(usage::QUICKLOOK));
    assert!(app.open_quick_look());
    let token = app.usage_token().ok_or("a scan token")?;
    assert!(!token.is_cancelled());
    app.close_quick_look();
    assert!(token.is_cancelled());
    app.pump(now);
    assert_ne!(app.usage().mode, usage::Mode::Analysed);
    Ok(())
}

#[test]
fn ctrl_enter_goes_to_the_entry() {
    let temp = scratch("ctrlenter");
    let inner = temp.0.join("top/inner");
    assert!(fs::create_dir_all(&inner).is_ok());
    assert!(fs::write(inner.join("dato.bin"), vec![7u8; 4096]).is_ok());
    let mut app = started(&temp.0);
    let now = Instant::now();

    assert!(app.open_quick_look());
    app.pump(now);
    assert_eq!(app.usage().mode, usage::Mode::Analysed);
    let step = app.quick_key(QuickKey::CtrlEnter, now);
    assert_eq!(step, Step::Go(temp.0.join("top/inner")));
    assert!(app.quick_look().is_none());
    app.pump(now);
    assert_eq!(
        app.window().location,
        Location::Folder(temp.0.join("top/inner"))
    );
}

#[test]
fn folder_properties_list_the_largest() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("props");
    let top = temp.0.join("top");
    assert!(fs::create_dir_all(top.join("grande")).is_ok());
    assert!(fs::write(top.join("grande/a.bin"), vec![1u8; 8192]).is_ok());
    assert!(fs::write(top.join("chico.txt"), b"x").is_ok());
    let mut app = started(&temp.0);
    let now = Instant::now();

    app.pending.push(crate::actions::Request::Dialog(
        crate::actions::DialogOp::Properties(vec![top.clone()]),
    ));
    app.open_dialogs();
    assert!(matches!(app.dialog(), Some(Dialog::Properties(_))));
    app.properties_arrived(properties::gather(&top, 0));
    assert!(app.usage().owned_by(usage::PROPERTIES));
    app.pump(now);
    let Some(Dialog::Properties(dialog)) = app.dialog() else {
        return Err("the properties are open".into());
    };
    let names: Vec<_> = dialog.largest().iter().map(|r| r.name.clone()).collect();
    assert_eq!(names.first().map(String::as_str), Some("grande"));
    assert!(names.len() <= properties::LARGEST);
    // The scan is not the quick look's: closing the dialog stops it.
    app.dialog_dismissed();
    app.usage_follow();
    assert!(!app.usage().owned_by(usage::PROPERTIES));
    Ok(())
}

#[test]
fn phone_dialog_follows_the_device() {
    let temp = scratch("phone");
    let mount = temp.0.join("galaxy");
    assert!(fs::create_dir_all(&mount).is_ok());
    let mut app = started(&mount);
    let mut phone = Device {
        id: "aa11".to_owned(),
        name: "Galaxy".to_owned(),
        connected: true,
        mount_path: mount.to_string_lossy().into_owned(),
        ..Device::default()
    };
    app.phones_listed(vec![phone.clone()]);

    assert!(app.open_phone_media());
    assert_eq!(app.phone_open(), Some("aa11"));
    let id = "aa11";
    let find = |app: &Siderita| crate::phone::find(&app.devices.phones, id).cloned();

    // Nothing plays: the transport is off, ring works.
    let device = find(&app);
    assert_eq!(
        crate::phone::press(crate::phone::play_key(), device.as_ref()),
        crate::phone::Act::None
    );
    assert_eq!(
        crate::phone::press(crate::phone::ring_key(), device.as_ref()),
        crate::phone::Act::Ring
    );

    // A track starts: the same dialog now plays, pauses and steps.
    phone.media_player = "org.mpris.MediaPlayer2.spotify".to_owned();
    phone.media_title = "Canción".to_owned();
    phone.media_playing = true;
    phone.media_can_pause = true;
    phone.media_can_next = true;
    phone.media_length = 200;
    phone.media_position = 50;
    app.phones_listed(vec![phone.clone()]);
    let device = find(&app);
    assert_eq!(
        crate::phone::press(crate::phone::play_key(), device.as_ref()),
        crate::phone::Act::Media("PlayPause")
    );
    assert_eq!(
        crate::phone::press(crate::phone::next_key(), device.as_ref()),
        crate::phone::Act::Media("Next")
    );
    assert_eq!(
        crate::phone::press(crate::phone::previous_key(), device.as_ref()),
        crate::phone::Act::None,
        "the phone cannot go back"
    );
    assert!((crate::phone::progress(&phone) - 0.25).abs() < f32::EPSILON);
    let shown = sheet_texts(&app);
    assert!(shown.iter().any(|t| t == "Canción"), "{shown:?}");
    assert!(shown.iter().any(|t| t == "Galaxy"));

    // It drops off: the controls go quiet and the dialog says so.
    phone.connected = false;
    app.phones_listed(vec![phone]);
    let device = find(&app);
    assert_eq!(
        crate::phone::press(crate::phone::ring_key(), device.as_ref()),
        crate::phone::Act::None
    );
    assert!(sheet_texts(&app).iter().any(|t| t == "Desconectado"));
    assert_eq!(
        crate::phone::press(crate::phone::done_key(), device.as_ref()),
        crate::phone::Act::Close
    );
}
