// language-contract: allow-non-english
// The tests assert the exact Spanish rows of the approved menus.
//! The menus' tests: rows, order, conditions and the action each pick does,
//! on the model; nothing is drawn.

use std::path::PathBuf;

use celestina_app::{MenuItem, MenuItemKind};

use super::*;
use crate::actions::{dispatch, ActionTarget, DialogOp, Launch, MarkOp, Request, WriteOp};

fn fact(name: &str, folder: bool, archive: bool) -> EntryFact {
    EntryFact {
        path: PathBuf::from(format!("/home/u/{name}")),
        folder,
        archive,
    }
}

fn labels(items: &[MenuItem]) -> Vec<String> {
    items
        .iter()
        .map(|item| match item.kind {
            MenuItemKind::Separator => "-".to_owned(),
            _ => item.label.clone(),
        })
        .collect()
}

fn entry<'a>(acting: &'a [EntryFact], f: impl FnOnce(&mut EntryMenu<'a>)) -> Vec<MenuItem> {
    let mut menu = EntryMenu {
        acting,
        ..EntryMenu::default()
    };
    f(&mut menu);
    entry_menu(&menu).model()
}

fn section_label(label: &str) -> String {
    label.to_uppercase()
}

#[test]
fn entry_menu_groups_follow_m2() {
    let file = [fact("notas.txt", false, false)];
    let items = entry(&file, |m| m.installed = &Target::APPLICATIONS);
    assert_eq!(
        labels(&items),
        [
            "Abrir",
            &section_label("Abrir en"),
            "Grafita",
            "Abrir con…",
            "-",
            "Copiar",
            "Cortar",
            "Renombrar",
            "Comprimir…",
            "-",
            "Añadir a favoritos",
            "Cambiar icono…",
            "Color del icono",
            "-",
            "Enviar a la papelera",
            "-",
            "Propiedades",
        ]
    );
    let hint = |label: &str| {
        items
            .iter()
            .find(|i| i.label == label)
            .and_then(|i| i.key.clone())
    };
    assert_eq!(hint("Abrir").as_deref(), Some("Intro"));
    assert_eq!(hint("Copiar").as_deref(), Some("Ctrl+C"));
    assert_eq!(hint("Cortar").as_deref(), Some("Ctrl+X"));
    assert_eq!(hint("Renombrar").as_deref(), Some("F2"));
    assert_eq!(hint("Enviar a la papelera").as_deref(), Some("Supr"));

    let folder = [fact("fotos", true, false)];
    let items = entry(&folder, |m| m.installed = &Target::APPLICATIONS);
    assert_eq!(
        labels(&items),
        [
            "Abrir carpeta",
            &section_label("Abrir en"),
            "Fluorita",
            "Hematita",
            "Abrir en pestaña nueva",
            "-",
            "Copiar",
            "Cortar",
            "Renombrar",
            "Comprimir…",
            "-",
            "Añadir a marcadores",
            "Añadir a favoritos",
            "Cambiar icono…",
            "Color del icono",
            "-",
            "Enviar a la papelera",
            "-",
            "Propiedades",
        ]
    );
}

#[test]
fn open_in_lists_only_applicable_apps() {
    let pdf = [fact("plano.pdf", false, false)];
    let phones = [Phone {
        id: "p1".into(),
        name: "Pixel".into(),
    }];
    let items = entry(&pdf, |m| {
        m.installed = &[Target::Grafita, Target::Calcita];
        m.phones = &phones;
    });
    let l = labels(&items);
    assert_eq!(
        &l[1..5],
        [
            &section_label("Abrir en"),
            "Grafita",
            "Calcita",
            "Enviar al móvil"
        ]
    );

    // An application that is not installed is not offered; a photo is not a PDF.
    let photo = [fact("foto.png", false, false)];
    let items = entry(&photo, |m| {
        m.installed = &[Target::Grafita, Target::Calcita]
    });
    assert!(!labels(&items).contains(&"Calcita".to_owned()));
    assert!(!labels(&items).contains(&"Fluorita".to_owned()));

    // Two phones: one row each, named.
    let two = [
        phones[0].clone(),
        Phone {
            id: "p2".into(),
            name: "Moto".into(),
        },
    ];
    let items = entry(&photo, |m| m.phones = &two);
    let l = labels(&items);
    assert!(l.contains(&"Enviar a Pixel".to_owned()) && l.contains(&"Enviar a Moto".to_owned()));

    // A mix of a folder and a file gets no block; a folder alone gets no phone.
    let mixed = [fact("a", true, false), fact("b.txt", false, false)];
    let items = entry(&mixed, |m| {
        m.installed = &Target::APPLICATIONS;
        m.phones = &phones;
    });
    assert!(!labels(&items).contains(&section_label("Abrir en")));
    let one = [fact("a", true, false)];
    let items = entry(&one, |m| m.phones = &phones);
    assert!(!labels(&items).contains(&"Enviar al móvil".to_owned()));
}

#[test]
fn multi_selection_hides_open_and_properties() {
    let two = [fact("a.txt", false, false), fact("b.txt", false, false)];
    let items = entry(&two, |m| m.installed = &Target::APPLICATIONS);
    let l = labels(&items);
    assert_eq!(
        l,
        [
            &section_label("Abrir en"),
            "Grafita",
            "-",
            "Copiar 2 elementos",
            "Cortar 2 elementos",
            "Renombrar 2 elementos…",
            "Comprimir 2 elementos…",
            "-",
            "Color del icono",
            "-",
            "Enviar 2 a la papelera",
        ]
    );
    let color = items.iter().find(|i| i.label == "Color del icono");
    assert_eq!(color.map(|i| i.enabled), Some(false));
}

#[test]
fn extract_only_when_all_are_archives() {
    let both = [fact("a.zip", false, true), fact("b.tar", false, true)];
    let l = labels(&entry(&both, |_| {}));
    assert!(l.contains(&"Extraer 2 archivos aquí".to_owned()));
    let one = [fact("a.zip", false, true)];
    assert!(labels(&entry(&one, |_| {})).contains(&"Extraer aquí".to_owned()));
    let mixed = [fact("a.zip", false, true), fact("b.txt", false, false)];
    let l = labels(&entry(&mixed, |_| {}));
    assert!(!l.iter().any(|label| label.starts_with("Extraer")));
}

#[test]
fn trash_menu_offers_restore_and_purge() {
    let one = [fact("viejo.txt", false, false)];
    let items = entry(&one, |m| m.trash = true);
    assert_eq!(
        labels(&items),
        ["Restaurar", "Eliminar permanentemente…", "Propiedades"]
    );
    assert_eq!(items[1].kind, MenuItemKind::Destructive);
    // Several: no properties, and the whole selection is restored or purged.
    let two = [fact("a", false, false), fact("b", false, false)];
    let flat = entry_menu(&EntryMenu {
        acting: &two,
        trash: true,
        ..EntryMenu::default()
    })
    .flat();
    assert_eq!(
        labels(&flat.items),
        ["Restaurar", "Eliminar permanentemente…"]
    );
    let target = ActionTarget {
        acting: two.iter().map(|e| e.path.clone()).collect(),
        clicked: Some(two[1].path.clone()),
        ..ActionTarget::default()
    };
    let request = flat
        .pick(0)
        .map(|action| dispatch(&action, &target, &mut FileClipboard::default()));
    assert_eq!(
        request,
        Some(Request::Write(WriteOp::Restore(
            two.iter().map(|e| e.path.clone()).collect()
        )))
    );
}

#[test]
fn colour_submenu_marks_the_current() {
    let one = [fact("notas.txt", false, false)];
    let items = entry(&one, |m| m.accent = Some("coral"));
    let color = items.iter().find(|i| i.label == "Color del icono");
    let sub = color.map(|i| i.submenu.clone()).unwrap_or_default();
    assert_eq!(
        labels(&sub),
        [
            "Automático",
            "Azul",
            "Cian",
            "Verde",
            "Violeta",
            "Coral",
            "Ámbar"
        ]
    );
    let current: Vec<&str> = sub
        .iter()
        .filter(|i| i.kind == MenuItemKind::Choice { current: true })
        .map(|i| i.label.as_str())
        .collect();
    assert_eq!(current, ["Coral"]);
    assert!(sub[0].swatch.is_none() && sub[1..].iter().all(|i| i.swatch.is_some()));

    let auto = entry(&one, |_| {});
    let sub = auto
        .iter()
        .find(|i| i.label == "Color del icono")
        .map(|i| i.submenu.clone())
        .unwrap_or_default();
    assert_eq!(sub[0].kind, MenuItemKind::Choice { current: true });

    // Flattened: a caption and the rows; the pick sets the accent.
    let flat = entry_menu(&EntryMenu {
        acting: &one,
        accent: Some("coral"),
        ..EntryMenu::default()
    })
    .flat();
    let at = flat.items.iter().position(|i| i.label == "Azul");
    let action = at.and_then(|i| flat.pick(i));
    assert_eq!(action, Some(Action::SetAccent(Some("blue"))));
    let caption = flat
        .items
        .iter()
        .position(|i| i.kind == MenuItemKind::Section && i.label == "COLOR DEL ICONO");
    assert!(caption.is_some());
}

#[test]
fn paste_lights_with_files_on_the_clipboard() {
    let mut clipboard = FileClipboard::default();
    let paste = |clipboard: &FileClipboard| {
        folder_menu(&FolderMenu {
            clipboard: Some(clipboard),
            ..FolderMenu::default()
        })
        .model()
        .into_iter()
        .find(|i| i.label == "Pegar")
        .map(|i| i.enabled)
    };
    assert_eq!(paste(&clipboard), Some(false));

    // A copy through the menu's own action lights it.
    let target = ActionTarget {
        acting: vec![PathBuf::from("/home/u/a.txt")],
        folder: Some(PathBuf::from("/home/u/dest")),
        ..ActionTarget::default()
    };
    assert_eq!(
        dispatch(&Action::Copy, &target, &mut clipboard),
        Request::None
    );
    assert_eq!(paste(&clipboard), Some(true));

    // Pasting asks the write stub for the copy into the folder on screen.
    let here = ActionTarget {
        folder: Some(PathBuf::from("/home/u/dest")),
        ..ActionTarget::default()
    };
    assert_eq!(
        dispatch(&Action::Paste, &here, &mut clipboard),
        Request::Write(WriteOp::Paste {
            dest: PathBuf::from("/home/u/dest"),
            paths: vec![PathBuf::from("/home/u/a.txt")],
            cut: false,
        })
    );
    dispatch(&Action::Cut, &target, &mut clipboard);
    assert!(clipboard.is_cut());
    clipboard.clear();
    assert_eq!(paste(&clipboard), Some(false));
    assert_eq!(
        dispatch(&Action::Paste, &here, &mut clipboard),
        Request::None
    );
}

#[test]
fn folder_menu_shows_undo_and_forget_only_when_they_apply() {
    let plain = labels(&folder_menu(&FolderMenu::default()).model());
    assert_eq!(
        plain,
        [
            "Nueva carpeta",
            "Nuevo archivo",
            "Pegar",
            "-",
            "Seleccionar todo",
            "Abrir en pestaña nueva",
            "Abrir terminal aquí",
            "Actualizar",
            "Mostrar elementos ocultos",
        ]
    );
    let more = folder_menu(&FolderMenu {
        undo: Some("Deshacer renombrar"),
        pinned_view: true,
        hidden_shown: true,
        ..FolderMenu::default()
    })
    .model();
    let l = labels(&more);
    assert_eq!(l[3], "Deshacer renombrar");
    assert!(l.contains(&"Olvidar la vista de esta carpeta".to_owned()));
    assert_eq!(
        l.last().map(String::as_str),
        Some("Ocultar elementos ocultos")
    );
}

#[test]
fn side_menus_follow_the_qt_conditions() {
    assert_eq!(
        labels(&path_menu().model()),
        ["Añadir a marcadores", "Abrir en pestaña nueva"]
    );
    // A virtual place has no tab, no properties; hidden places add a row.
    assert_eq!(
        labels(&place_menu("Papelera", false, true).model()),
        ["Ocultar «Papelera»", "Mostrar lugares ocultos"]
    );
    assert_eq!(
        labels(&place_menu("Descargas", true, false).model()),
        [
            "Abrir en pestaña nueva",
            "Ocultar «Descargas»",
            "Propiedades"
        ]
    );
    // A system volume has no rename or format; unmounted dims the tab.
    let system = volume_menu(&VolumeMenu {
        mounted: false,
        system: true,
        ..VolumeMenu::default()
    })
    .model();
    assert_eq!(
        labels(&system),
        ["Abrir en pestaña nueva", "Ocultar dispositivo"]
    );
    assert!(!system[0].enabled);
    let usb = volume_menu(&VolumeMenu {
        mounted: true,
        can_label: true,
        any_hidden: true,
        ..VolumeMenu::default()
    })
    .model();
    assert_eq!(
        labels(&usb),
        [
            "Abrir en pestaña nueva",
            "Cambiar nombre",
            "Formatear…",
            "Ocultar dispositivo",
            "Propiedades",
            "Mostrar dispositivos ocultos"
        ]
    );
    // The first bookmark cannot go up, the last cannot go down.
    let first = bookmark_menu(0, 3, true).model();
    assert!(!first[1].enabled && first[2].enabled);
    let last = bookmark_menu(2, 3, false).model();
    assert!(last[1].enabled && !last[2].enabled);
    assert_eq!(
        labels(&last),
        ["Renombrar", "Subir", "Bajar", "-", "Quitar de marcadores"]
    );
    assert_eq!(favorite_menu().model().len(), 4);
    assert!(!phone_menu(false).model()[0].enabled);
}

#[test]
fn a_pick_reaches_its_target_and_a_caption_reaches_nothing() {
    let flat = bookmark_menu(1, 3, true).flat();
    let target = ActionTarget {
        index: Some(1),
        ..ActionTarget::default()
    };
    let mut clipboard = FileClipboard::default();
    let up = flat.pick(1).map(|a| dispatch(&a, &target, &mut clipboard));
    assert_eq!(
        up,
        Some(Request::Marks(MarkOp::MoveBookmark { from: 1, up: true }))
    );
    assert_eq!(flat.pick(4), None, "a separator is not a pick");
    assert_eq!(flat.pick(99), None);

    let open = ActionTarget {
        acting: vec![PathBuf::from("/home/u/notas.txt")],
        ..ActionTarget::default()
    };
    assert_eq!(
        dispatch(&Action::Open, &open, &mut clipboard),
        Request::Launch(Launch::File(PathBuf::from("/home/u/notas.txt")))
    );
    assert_eq!(
        dispatch(&Action::Rename, &open, &mut clipboard),
        Request::Dialog(DialogOp::Rename(PathBuf::from("/home/u/notas.txt")))
    );
    // Properties of a place name its folder.
    let place = ActionTarget {
        folder: Some(PathBuf::from("/home/u/Descargas")),
        ..ActionTarget::default()
    };
    assert_eq!(
        dispatch(&Action::Properties, &place, &mut clipboard),
        Request::Dialog(DialogOp::Properties(vec![PathBuf::from(
            "/home/u/Descargas"
        )]))
    );
}

#[test]
fn paste_lights_for_a_foreign_clipboard() {
    let lit = |foreign: bool| {
        folder_menu(&FolderMenu {
            clipboard: Some(&FileClipboard::default()),
            foreign,
            ..FolderMenu::default()
        })
        .model()
        .into_iter()
        .find(|i| i.label == "Pegar")
        .map(|i| i.enabled)
    };
    assert_eq!(lit(false), Some(false));
    assert_eq!(lit(true), Some(true));
}
