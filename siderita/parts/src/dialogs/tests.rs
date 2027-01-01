//! The dialogs' tests: state is pure; views are built through the real
//! control surface and read for their texts and nodes.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

use celestina_app::{
    controls::testing::{laid_out, texts},
    ControlSurface, SurfaceLook, View, ViewCx,
};
use celestina_paint::{PixmapId, Theme};
use celestina_ui::Tree;

use super::batch::Mark;
use super::open_with::AppIcon;
use super::properties::{self, Properties, Volume};
use super::*;
use crate::apps::{Choices, DesktopApp};
use crate::copy;

fn build(make: impl Fn(&ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (1120.0, 720.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| make(cx))
}

fn shown(make: impl Fn(&ViewCx<'_>) -> View) -> Vec<String> {
    let mut out = Vec::new();
    texts(&build(make), &mut out);
    out
}

fn names(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(|n| PathBuf::from("/d").join(n)).collect()
}

#[test]
fn invalid_names_show_before_creating() {
    let mut dialog = NameDialog::new(NameKind::Folder, PathBuf::from("/d"), names(&["a.txt"]));
    assert!(!dialog.can_create(), "empty is off, and says nothing");
    assert_eq!(dialog.error(), None);
    for (typed, said) in [
        ("a/b", copy::NAME_SLASH.to_owned()),
        ("..", copy::NAME_RESERVED.to_owned()),
        ("a\0b", copy::NAME_NUL.to_owned()),
        ("a.txt", copy::name_exists("a.txt")),
    ] {
        dialog.set_text(typed);
        assert_eq!(dialog.error(), Some(said.clone()), "{typed:?}");
        assert!(!dialog.can_create());
        assert_eq!(dialog.press(confirm_key()), Answer::Stay);
        let lines = shown(|cx| dialog.view(cx));
        assert!(
            lines.contains(&said),
            "{typed:?} shows {said:?} in {lines:?}"
        );
    }
    dialog.set_text("fine");
    assert_eq!(dialog.error(), None);
    assert_eq!(
        dialog.press(confirm_key()),
        Answer::Confirm(Confirmed::NewFolder {
            dir: PathBuf::from("/d"),
            name: OsString::from("fine"),
        })
    );
    let lines = shown(|cx| dialog.view(cx));
    assert!(
        lines.contains(&copy::NEW_CREATE.to_owned()),
        "the verb, not Aceptar"
    );
}

#[test]
fn batch_preview_marks_clashes() {
    let sources = paths(&["a.jpg", "b.jpg"]);
    let mut dialog = BatchDialog::new(sources.clone(), names(&["a.jpg", "b.jpg", "img-02.jpg"]));
    assert!(!dialog.can_rename(), "nothing changes yet");
    dialog.set_pattern("img-##");
    let rows = dialog.preview();
    assert_eq!(rows[0].new, "img-01.jpg");
    assert_eq!(rows[0].mark, Mark::Changed);
    assert_eq!(rows[1].new, "img-02.jpg");
    assert_eq!(rows[1].mark, Mark::Clash, "a file already has that name");
    assert!(dialog.has_clash() && !dialog.can_rename());
    let lines = shown(|cx| dialog.view(cx));
    assert!(lines.contains(&copy::BATCH_CLASH.to_owned()));
    dialog.set_start("5");
    let rows = dialog.preview();
    assert_eq!(rows[0].new, "img-05.jpg");
    assert_eq!(rows[1].new, "img-06.jpg");
    assert!(dialog.can_rename());
    assert_eq!(
        dialog.press(confirm_key()),
        Answer::Confirm(Confirmed::BatchRename(vec![
            (sources[0].clone(), OsString::from("img-05.jpg")),
            (sources[1].clone(), OsString::from("img-06.jpg")),
        ]))
    );
    dialog.set_pattern("same");
    assert!(
        dialog.preview().iter().all(|r| r.mark == Mark::Clash),
        "two new names that are one"
    );
    dialog.set_pattern("");
    dialog.set_find("a");
    dialog.set_replace("z");
    assert_eq!(dialog.preview()[0].new, "z.jpg");
    assert_eq!(dialog.preview()[1].mark, Mark::Unchanged);
}

#[test]
fn compress_switches_zip_and_targz() {
    let mut dialog = CompressDialog::new(paths(&["plans"]), names(&["plans.zip"]));
    assert_eq!(dialog.format(), ArchiveFormat::Zip);
    assert_eq!(
        dialog.name(),
        "plans (nuevo).zip",
        "the taken name is made new"
    );
    assert_eq!(dialog.help(), copy::COMPRESS_HELP_ZIP);
    dialog.press(compress::format_key_segment(1));
    assert_eq!(dialog.format(), ArchiveFormat::TarGz);
    assert_eq!(
        dialog.name(),
        "plans.tar.gz",
        "the name follows until typed"
    );
    assert_eq!(dialog.help(), copy::COMPRESS_HELP_TARGZ);
    dialog.typed(FIELD_NAME, "mine");
    dialog.press(compress::format_key_segment(0));
    assert_eq!(dialog.name(), "mine", "a typed name stays");
    let lines = shown(|cx| dialog.view(cx));
    assert!(lines.contains(&copy::COMPRESS_FORMAT_TARGZ.to_owned()));
    assert!(lines.contains(&copy::COMPRESS_HELP_ZIP.to_owned()));
    assert_eq!(
        dialog.press(confirm_key()),
        Answer::Confirm(Confirmed::Compress {
            sources: paths(&["plans"]),
            into: PathBuf::from("/d"),
            name: "mine".to_owned(),
            format: ArchiveFormat::Zip,
        })
    );
    dialog.typed(FIELD_NAME, "");
    assert_eq!(dialog.press(confirm_key()), Answer::Stay, "empty is off");
}

#[test]
fn a_password_can_be_pasted() {
    let mut dialog = PasswordDialog::new(PathBuf::from("/d/x.zip"));
    assert!(dialog.input_mut().takes_paste());
    dialog.wrong();
    assert!(dialog.input_mut().takes_paste());
}

#[test]
fn wrong_password_keeps_the_dialog() {
    let mut dialog = PasswordDialog::new(PathBuf::from("/d/x.zip"));
    assert!(!dialog.can_extract());
    assert_eq!(dialog.press(confirm_key()), Answer::Stay, "nothing typed");
    let lines = shown(|cx| dialog.view(cx));
    assert!(lines.contains(&copy::PASSWORD_TITLE.to_owned()));
    assert!(lines.contains(&copy::password_needed("x.zip")));
    dialog.wrong();
    assert!(
        dialog.is_wrong() && !dialog.can_extract(),
        "asked again, field empty"
    );
    let lines = shown(|cx| dialog.view(cx));
    assert!(lines.contains(&copy::PASSWORD_WRONG_TITLE.to_owned()));
    assert!(lines.contains(&copy::password_retry("x.zip")));
    assert_eq!(
        dialog.press(cancel_key()),
        Answer::Confirm(Confirmed::PasswordSkipped {
            archive: PathBuf::from("/d/x.zip")
        })
    );
}

#[test]
fn conflict_offers_apply_to_all() {
    let mut many = ConflictDialog::new("a.txt", 3);
    assert!(many.offers_all());
    let lines = shown(|cx| many.view(cx));
    assert!(lines.contains(&copy::conflict_all(3)));
    assert!(lines.contains(&copy::conflict_body("a.txt", 2)));
    many.press(conflict::all_key());
    assert!(many.applies_to_all());
    assert_eq!(
        many.press(confirm_key()),
        Answer::Confirm(Confirmed::Conflict {
            resolution: Resolution::Replace,
            all: true
        })
    );
    assert_eq!(
        many.press(cancel_key()),
        Answer::Confirm(Confirmed::Conflict {
            resolution: Resolution::Cancel,
            all: false
        }),
        "cancelling aborts the paste, not the rest one by one"
    );
    assert_eq!(
        many.press(second_key()),
        Answer::Confirm(Confirmed::Conflict {
            resolution: Resolution::KeepBoth,
            all: true
        })
    );
    let mut one = ConflictDialog::new("a.txt", 1);
    let lines = shown(|cx| one.view(cx));
    assert!(!lines.iter().any(|l| l.contains(&copy::conflict_all(1))));
    one.press(conflict::all_key());
    assert!(!one.applies_to_all());
    assert_eq!(
        one.press(third_key()),
        Answer::Confirm(Confirmed::Conflict {
            resolution: Resolution::Skip,
            all: false
        })
    );
}

#[test]
fn purge_asks_first() -> Result<(), Box<dyn std::error::Error>> {
    let doomed = paths(&["old.odt"]);
    let Ok(mut dialog) = Dialog::from_request(
        Request::Write(WriteOp::Purge(doomed.clone())),
        &Facts::default(),
    ) else {
        return Err("a purge opens a question, it is not written".into());
    };
    assert_eq!(dialog.focus(), Some(cancel_key()), "it opens on Cancel");
    assert_eq!(dialog.dismiss(), Answer::Close, "Escape deletes nothing");
    assert_eq!(dialog.press(cancel_key()), Answer::Close);
    assert_eq!(
        dialog.press(confirm_key()),
        Answer::Confirm(Confirmed::Purge(doomed))
    );
    let lines = shown(|cx| PurgeDialog::new(paths(&["old.odt"])).view(cx));
    assert!(lines.contains(&copy::PURGE_TITLE.to_owned()));
    assert!(lines.contains(&copy::purge_body(&["old.odt".to_owned()])));
    assert!(matches!(
        Dialog::from_request(
            Request::Write(WriteOp::Trash(paths(&["a"]))),
            &Facts::default()
        ),
        Err(Request::Write(WriteOp::Trash(_)))
    ));
    assert!(matches!(
        Dialog::from_request(
            Request::Dialog(DialogOp::Rename(PathBuf::from("/d/a"))),
            &Facts::default()
        ),
        Err(Request::Dialog(DialogOp::Rename(_)))
    ));
    Ok(())
}

fn volume_target() -> FormatTarget {
    FormatTarget {
        device: "stick".to_owned(),
        name: "STICK".to_owned(),
        node: "/dev/sdb1".to_owned(),
        capacity: 32 * 1024 * 1024 * 1024,
        disk: Some(("/dev/sdb".to_owned(), 32 * 1024 * 1024 * 1024)),
        label: "KINGSTON".to_owned(),
    }
}

#[test]
fn fat32_name_limit_shows_under_the_field() {
    let mut dialog = FormatDialog::new(volume_target());
    assert_eq!(dialog.fs(), FsKind::ExFat);
    assert!(dialog.can_format());
    dialog.press(format::fs_key(1));
    assert_eq!(dialog.fs(), FsKind::Fat32);
    dialog.typed(FIELD_LABEL, "abcdefghijkl");
    assert_eq!(dialog.label(), "ABCDEFGHIJKL", "FAT32 keeps capitals");
    assert_eq!(dialog.label_error(), Some(copy::LABEL_FAT_LONG.to_owned()));
    assert!(!dialog.can_format());
    assert_eq!(dialog.press(confirm_key()), Answer::Stay);
    let lines = shown(|cx| dialog.view(cx));
    assert!(
        lines.contains(&copy::LABEL_FAT_LONG.to_owned()),
        "{lines:?}"
    );
    dialog.typed(FIELD_LABEL, "ok");
    assert!(dialog.can_format());
    assert_eq!(
        dialog.press(confirm_key()),
        Answer::Confirm(Confirmed::Format {
            device: "stick".to_owned(),
            fs: FsKind::Fat32,
            label: "OK".to_owned(),
            quick: true,
            whole_disk: false,
        })
    );
    assert_eq!(
        format::label_error(FsKind::Fat32, "a.b"),
        Some(copy::label_fat_forbidden('.'))
    );
    let mut small = volume_target();
    small.capacity = 32 * 1024 * 1024;
    small.disk = None;
    let mut dialog = FormatDialog::new(small);
    dialog.set_fs(FsKind::Fat32);
    assert!(dialog.too_small() && !dialog.can_format());
    let lines = shown(|cx| dialog.view(cx));
    assert!(lines.contains(&copy::FORMAT_TOO_SMALL.to_owned()));
    dialog.set_fs(FsKind::Ntfs);
    dialog.set_present(false);
    assert_eq!(dialog.warning(), copy::FORMAT_GONE);
    assert!(!dialog.can_format());
}

#[test]
fn properties_rows_match_today() {
    let file = Properties {
        name: "plan.pdf".to_owned(),
        path: "/home/ana/plan.pdf".to_owned(),
        kind: copy::KIND_FILE,
        size: Some(4_403_200),
        permissions: "rw-r--r--".to_owned(),
        owner: "ana · ana".to_owned(),
        modified: "2026-12-17 21:04".to_owned(),
        symlink_target: None,
        is_dir: false,
        volume: Some(Volume {
            free: 13_207_024_435,
            total: 500_068_036_608,
        }),
        format: "ext4 · /dev/nvme0n1p2".to_owned(),
    };
    let mut dialog = PropertiesDialog::new(PathBuf::from("/home/ana/plan.pdf"), 0);
    assert!(dialog.rows().is_empty(), "nothing is shown before the read");
    dialog.loaded(file.clone());
    let rows: Vec<(&str, String)> = dialog
        .rows()
        .into_iter()
        .map(|r| (r.label, r.value))
        .collect();
    assert_eq!(
        rows,
        vec![
            (copy::PROP_SIZE, "4,2 MiB · 4403200 bytes".to_owned()),
            (copy::PROP_FREE, copy::free_of("12,3 GiB", "465,7 GiB")),
            (copy::PROP_FORMAT, "ext4 · /dev/nvme0n1p2".to_owned()),
            (copy::PROP_MODIFIED, "2026-12-17 21:04".to_owned()),
            (copy::PROP_PERMISSIONS, "rw-r--r-- · ana · ana".to_owned()),
        ]
    );
    assert!(
        dialog.rows()[1].used.is_some_and(|u| u > 0.9),
        "the used share fills the bar"
    );
    let mut tiny = file.clone();
    tiny.size = Some(812);
    tiny.volume = None;
    tiny.format.clear();
    tiny.modified.clear();
    tiny.symlink_target = Some("/x/target".to_owned());
    dialog.loaded(tiny);
    let rows: Vec<&str> = dialog.rows().iter().map(|r| r.label).collect();
    assert_eq!(
        rows,
        vec![copy::PROP_SIZE, copy::PROP_PERMISSIONS, copy::PROP_LINK]
    );
    assert_eq!(dialog.rows()[0].value, "812 bytes");
    let lines = shown(|cx| dialog.view(cx));
    assert!(lines.contains(&format!("{} · {}", copy::KIND_FILE, "/home/ana/plan.pdf")));
    // A folder: its total is pending, then known, then unreadable.
    let mut folder = file;
    folder.is_dir = true;
    folder.size = None;
    folder.kind = copy::KIND_FOLDER;
    dialog.loaded(folder);
    assert_eq!(dialog.rows()[0].value, copy::PROP_CALCULATING);
    dialog.folder_total(Some(1_288_490_189));
    assert_eq!(dialog.rows()[0].value, "1,2 GiB");
    dialog.folder_total(None);
    assert_eq!(dialog.rows()[0].value, copy::PROP_UNREADABLE_SIZE);
    assert_eq!(dialog.size(), celestina_app::modal::DialogSize::XWide);
}

#[test]
fn properties_read_a_real_file() {
    let dir = std::env::temp_dir().join(format!("siderita-props-{}", std::process::id()));
    assert!(std::fs::create_dir_all(dir.join("sub")).is_ok());
    assert!(std::fs::write(dir.join("f.txt"), b"hello").is_ok());
    assert!(std::fs::write(dir.join("sub").join("g"), b"12345678").is_ok());
    let file = properties::gather(&dir.join("f.txt"), 0);
    assert_eq!(file.size, Some(5));
    assert_eq!(file.kind, copy::KIND_FILE);
    assert_eq!(file.permissions.len(), 9);
    assert_eq!(file.modified.len(), 16);
    let folder = properties::gather(&dir, 0);
    assert!(folder.is_dir && folder.size.is_none());
    assert_eq!(properties::folder_size(&dir), Some(13));
    assert_eq!(properties::folder_size(&dir.join("missing")), None);
    let gone = properties::gather(&dir.join("missing"), 0);
    assert_eq!(gone.kind, copy::PROP_UNAVAILABLE);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(properties::format_permissions(0o100_755), "rwxr-xr-x");
    assert!(
        properties::volume(&std::env::temp_dir()).is_some_and(|v| v.total >= v.free && v.total > 0)
    );
}

fn app(name: &str, id: &str) -> DesktopApp {
    let _ = name;
    DesktopApp {
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

#[test]
fn open_with_lists_app_icons() {
    let mut dialog = OpenWithDialog::new(PathBuf::from("/d/plan.pdf"));
    let lines = shown(|cx| dialog.view(cx));
    assert!(lines.contains(&copy::OPEN_WITH_LOADING.to_owned()));
    assert_eq!(
        dialog.press(confirm_key()),
        Answer::Stay,
        "nothing to open with yet"
    );
    dialog.loaded(Some(Choices {
        mime: "application/pdf".to_owned(),
        apps: vec![
            app("Calcita", "calcita.desktop"),
            app("Viewer", "viewer.desktop"),
        ],
        default_index: Some(1),
    }));
    assert_eq!(dialog.selected(), Some(1), "the default is preselected");
    assert_eq!(dialog.icon_of(0), AppIcon::Generic);
    dialog.set_icons(vec![("calcita.desktop".to_owned(), PixmapId(7))]);
    assert_eq!(dialog.icon_of(0), AppIcon::Image(PixmapId(7)));
    assert_eq!(dialog.icon_of(1), AppIcon::Generic);
    let view = build(|cx| dialog.view(cx));
    let tree = laid_out(view.clone(), (600.0, 600.0));
    for i in 0..2 {
        assert!(
            tree.node_by_key(open_with::icon_key(i)).is_some(),
            "row {i} has its icon"
        );
    }
    let mut lines = Vec::new();
    texts(&view, &mut lines);
    assert!(lines.contains(&copy::OPEN_WITH_DEFAULT_BADGE.to_owned()));
    assert!(lines.contains(&"Calcita".to_owned()));
    dialog.press(open_with::row_key(0));
    dialog.move_selection(5);
    assert_eq!(dialog.selected(), Some(1), "stops at the end");
    assert_eq!(
        dialog.press(second_key()),
        Answer::Confirm(Confirmed::OpenWith {
            path: PathBuf::from("/d/plan.pdf"),
            app_id: "viewer.desktop".to_owned(),
            make_default: true,
        })
    );
    dialog.loaded(Some(Choices::default()));
    let lines = shown(|cx| dialog.view(cx));
    assert!(lines.contains(&copy::OPEN_WITH_EMPTY.to_owned()));
    assert_eq!(dialog.press(confirm_key()), Answer::Stay);
}

#[test]
fn the_icon_grid_picks_and_resets() {
    let mut dialog =
        IconDialog::for_kind(PathBuf::from("/d/x"), true, Some("folder-music".to_owned()));
    assert_eq!(dialog.options()[3].0, "folder-music");
    assert_eq!(
        dialog.press(icon::cell_key(3)),
        Answer::Confirm(Confirmed::Icon {
            path: PathBuf::from("/d/x"),
            icon: Some("folder-music")
        })
    );
    assert_eq!(
        dialog.press(second_key()),
        Answer::Confirm(Confirmed::Icon {
            path: PathBuf::from("/d/x"),
            icon: None
        })
    );
    let tree = laid_out(build(|cx| dialog.view(cx)), (600.0, 600.0));
    assert!(tree
        .node_by_key(icon::cell_key(dialog.options().len() - 1))
        .is_some());
    let files = IconDialog::for_kind(PathBuf::from("/d/y"), false, None);
    assert_eq!(files.options().len(), 11);
}

#[test]
fn sizes_read_as_the_dialogs_of_today() {
    assert_eq!(size_es(812), "812 B");
    assert_eq!(size_es(2048), "2 KiB");
    assert_eq!(size_es(32 * 1024 * 1024 * 1024 - 1), "32,0 GiB");
}
