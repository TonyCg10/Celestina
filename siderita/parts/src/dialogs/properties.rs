//! The properties dialog: the rows of one entry as today's dialog gives them (size,
//! free space, file system, modified, permissions, link target), read off the
//! loop. Kind, MIME and access time are deliberately not shown.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use celestina_app::{
    controls::{button, card, ButtonKind},
    list::ListState,
    modal::DialogSize,
    Key, ViewCx,
};
use celestina_app_pieces::usage::{usage_list, UsageRow};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Justify, Track, View};

use super::{confirm_button, confirm_key, second_key, size_es, text_style, Answer, Confirmed};
use crate::copy;
use crate::fsformat;
use crate::icon::entry_icon;
use siderita_model::entry::{format_date, Entry, EntryKind};

/// Free and total bytes of the volume holding an entry, as the user may use
/// them (the blocks free to a non-root user, not the reserved ones).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Volume {
    pub free: u64,
    pub total: u64,
}

/// Everything the dialog shows about one entry, already formatted.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Properties {
    pub name: String,
    pub path: String,
    pub kind: &'static str,
    /// A file's size in bytes; `None` for a folder.
    pub size: Option<u64>,
    pub permissions: String,
    pub owner: String,
    pub modified: String,
    pub symlink_target: Option<String>,
    pub is_dir: bool,
    pub volume: Option<Volume>,
    /// `NTFS · /dev/sda1`, empty when it cannot be told.
    pub format: String,
}

/// Free and total space of the file system holding `path`, as `statvfs`
/// reports them to this user (`f_bavail`, not the root-reserved blocks).
pub fn volume(path: &Path) -> Option<Volume> {
    let stat = rustix::fs::statvfs(path).ok()?;
    Some(Volume {
        free: stat.f_bavail.saturating_mul(stat.f_frsize),
        total: stat.f_blocks.saturating_mul(stat.f_frsize),
    })
}

/// Reads `path` (the link itself, not its target) and formats it. A folder's
/// size is not read here: [`folder_size`] walks it.
pub fn gather(path: &Path, utc_offset: i64) -> Properties {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let mut props = Properties {
        name,
        path: path.to_string_lossy().into_owned(),
        ..Properties::default()
    };
    let Ok(meta) = fs::symlink_metadata(path) else {
        props.kind = copy::PROP_UNAVAILABLE;
        return props;
    };
    let file_type = meta.file_type();
    props.is_dir = file_type.is_dir();
    props.symlink_target = if file_type.is_symlink() {
        fs::read_link(path)
            .ok()
            .map(|target| target.to_string_lossy().into_owned())
    } else {
        None
    };
    props.kind = if file_type.is_symlink() {
        copy::KIND_SYMLINK
    } else if file_type.is_dir() {
        copy::KIND_FOLDER
    } else if file_type.is_file() {
        copy::KIND_FILE
    } else {
        copy::PROP_SPECIAL
    };
    props.size = (!file_type.is_dir()).then_some(meta.len());
    props.permissions = format_permissions(meta.mode());
    props.owner = format_owner(meta.uid(), meta.gid());
    props.modified = if meta.mtime() == 0 {
        String::new()
    } else {
        format_date(meta.mtime(), utc_offset)
    };
    props.volume = volume(path);
    props.format = fsformat::describe(path);
    props
}

/// The bytes under a folder, counting what it holds without following links;
/// `None` when the folder cannot be read at all. Bounded by `MAX_ENTRIES`.
pub fn folder_size(root: &Path) -> Option<u64> {
    const MAX_ENTRIES: usize = 2_000_000;
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut pending = vec![root.to_path_buf()];
    let mut first = true;
    while let Some(dir) = pending.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) if first => return None,
            Err(_) => continue,
        };
        first = false;
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return Some(total);
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                pending.push(entry.path());
            } else {
                total = total.saturating_add(meta.len());
            }
        }
    }
    Some(total)
}

/// The low 9 permission bits as `rwxr-xr-x`.
pub(crate) fn format_permissions(mode: u32) -> String {
    const FLAGS: [(u32, char); 9] = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    FLAGS
        .iter()
        .map(|&(bit, ch)| if mode & bit != 0 { ch } else { '-' })
        .collect()
}

/// `usuario · grupo`, names from `/etc/passwd` and `/etc/group`, the number
/// when a name is not found.
pub(crate) fn format_owner(uid: u32, gid: u32) -> String {
    let user = lookup_name("/etc/passwd", uid).unwrap_or_else(|| uid.to_string());
    let group = lookup_name("/etc/group", gid).unwrap_or_else(|| gid.to_string());
    format!("{user} · {group}")
}

fn lookup_name(database: &str, id: u32) -> Option<String> {
    let contents = fs::read_to_string(database).ok()?;
    let wanted = id.to_string();
    for line in contents.lines() {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let _password = fields.next();
        if fields.next() == Some(wanted.as_str()) {
            return Some(name.to_owned());
        }
    }
    None
}

/// What a folder's total is while the walk runs and after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderTotal {
    Pending,
    Total(u64),
    Unreadable,
}

/// What a folder holds, counted by the usage walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Content {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
}

/// How many of the largest entries the folder's properties list.
pub const LARGEST: usize = 4;

/// One row of the info box.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: &'static str,
    pub value: String,
    /// The used share of the volume, as a bar under the value.
    pub used: Option<f32>,
}

#[derive(Debug)]
pub struct PropertiesDialog {
    path: PathBuf,
    utc_offset: i64,
    props: Option<Properties>,
    total: FolderTotal,
    /// What the usage walk found, once it ends.
    content: Option<Content>,
    /// The folder's largest entries, biggest first.
    largest: Vec<UsageRow>,
    /// The list of them never scrolls: it only draws the rows.
    state: ListState,
}

impl PropertiesDialog {
    pub fn new(path: PathBuf, utc_offset: i64) -> PropertiesDialog {
        PropertiesDialog {
            path,
            utc_offset,
            props: None,
            total: FolderTotal::Pending,
            content: None,
            largest: Vec::new(),
            state: ListState::new(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn utc_offset(&self) -> i64 {
        self.utc_offset
    }

    pub fn loaded(&mut self, props: Properties) {
        self.props = Some(props);
    }

    pub fn folder_total(&mut self, size: Option<u64>) {
        self.total = size.map_or(FolderTotal::Unreadable, FolderTotal::Total);
    }

    /// The usage walk ended: the folder's content and its largest entries.
    pub fn usage(&mut self, content: Content, mut largest: Vec<UsageRow>) {
        self.total = FolderTotal::Total(content.bytes);
        self.content = Some(content);
        largest.truncate(LARGEST);
        self.largest = largest;
    }

    /// The usage walk found nothing to read.
    pub fn usage_failed(&mut self) {
        self.total = FolderTotal::Unreadable;
    }

    pub fn largest(&self) -> &[UsageRow] {
        &self.largest
    }

    pub fn is_folder(&self) -> bool {
        self.props.as_ref().is_some_and(|p| p.is_dir)
    }

    /// 440 for a file, 540 for a folder (the batch 3 board).
    pub fn size(&self) -> DialogSize {
        if self.is_folder() {
            DialogSize::XWide
        } else {
            DialogSize::Wide
        }
    }

    /// The rows in order; a row with nothing to say is not listed.
    pub fn rows(&self) -> Vec<Row> {
        let Some(p) = &self.props else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        let size = match (p.is_dir, p.size) {
            (true, _) => Some(match (self.total, self.content) {
                (FolderTotal::Pending, _) => copy::PROP_CALCULATING.to_owned(),
                (FolderTotal::Total(_), Some(c)) => copy::prop_content(
                    &crate::quicklook::usage::grouped(c.files),
                    &crate::quicklook::usage::grouped(c.folders),
                    &size_es(c.bytes),
                ),
                (FolderTotal::Total(n), None) => size_es(n),
                (FolderTotal::Unreadable, _) => copy::PROP_UNREADABLE_SIZE.to_owned(),
            }),
            (false, Some(n)) => Some(size_full_es(n)),
            (false, None) => None,
        };
        let label = if p.is_dir {
            copy::PROP_CONTENT
        } else {
            copy::PROP_SIZE
        };
        rows.extend(size.map(|value| Row {
            label,
            value,
            used: None,
        }));
        if let Some(v) = p.volume.filter(|v| v.total > 0) {
            rows.push(Row {
                label: copy::PROP_FREE,
                value: copy::free_of(&size_es(v.free), &size_es(v.total)),
                used: Some(1.0 - v.free.min(v.total) as f32 / v.total as f32),
            });
        }
        let mut push = |label, value: &str| {
            if !value.is_empty() {
                rows.push(Row {
                    label,
                    value: value.to_owned(),
                    used: None,
                });
            }
        };
        push(copy::PROP_FORMAT, &p.format);
        push(copy::PROP_MODIFIED, &p.modified);
        if !p.permissions.is_empty() {
            push(
                copy::PROP_PERMISSIONS,
                &format!("{} · {}", p.permissions, p.owner),
            );
        }
        push(
            copy::PROP_LINK,
            p.symlink_target.as_deref().unwrap_or_default(),
        );
        rows
    }

    pub fn press(&mut self, key: Key) -> Answer {
        if key == confirm_key() {
            Answer::Close
        } else if key == second_key() && self.is_folder() {
            Answer::Confirm(Confirmed::Hematita(self.path.clone()))
        } else {
            Answer::Stay
        }
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let (name, sub, kind) = match &self.props {
            Some(p) => (
                p.name.clone(),
                format!("{} · {}", p.kind, p.path),
                if p.is_dir {
                    EntryKind::Folder
                } else if p.symlink_target.is_some() {
                    EntryKind::Symlink
                } else {
                    EntryKind::File
                },
            ),
            None => (
                self.path
                    .file_name()
                    .unwrap_or(self.path.as_os_str())
                    .to_string_lossy()
                    .into_owned(),
                String::new(),
                EntryKind::File,
            ),
        };
        let entry = Entry::new(self.path.clone(), kind);
        let mut head = view::row(Key::named("sid-props-head")).gap(cx.theme.spacing.md);
        head.style.align_items = taffy::AlignItems::CENTER;
        let head = head.children([
            entry_icon(Key::named("sid-props-icon"), &entry, 20.0, cx.theme),
            view::col(Key::named("sid-props-names"))
                .grow()
                .min_width(0.0)
                .children([
                    view::text(
                        Key::named("sid-props-name"),
                        &name,
                        text_style(
                            cx,
                            cx.theme.type_scale.title,
                            Weight::Semibold,
                            Role::TextHi,
                        ),
                    )
                    .elide_middle(),
                    view::text(
                        Key::named("sid-props-sub"),
                        &sub,
                        text_style(
                            cx,
                            cx.theme.type_scale.row_secondary,
                            Weight::Regular,
                            Role::TextLo,
                        ),
                    )
                    .elide_middle(),
                ]),
        ]);
        let rows = self.rows().into_iter().enumerate().map(|(i, row)| {
            let mut line =
                view::col(Key::indexed("sid-props-row", i as u64)).gap(cx.theme.spacing.sm);
            line = line.padding_xy(cx.theme.spacing.md, cx.theme.spacing.md);
            let mut parts = vec![view::grid(Key::indexed("sid-props-line", i as u64))
                .columns(&[Track::Px(120.0), Track::Share(1.0)])
                .gap(cx.theme.spacing.md)
                .children([
                    view::text(
                        Key::indexed("sid-props-label", i as u64),
                        row.label,
                        text_style(cx, cx.theme.type_scale.body, Weight::Regular, Role::TextLo),
                    ),
                    view::text(
                        Key::indexed("sid-props-value", i as u64),
                        &row.value,
                        celestina_paint::TextStyle {
                            tabular: true,
                            ..text_style(
                                cx,
                                cx.theme.type_scale.body,
                                Weight::Regular,
                                Role::TextHi,
                            )
                        },
                    )
                    .wrap()
                    .min_width(0.0),
                ])];
            if let Some(used) = row.used {
                parts.push(
                    view::row(Key::indexed("sid-props-track", i as u64))
                        .size(280.0, 4.0) // style: allow fixed geometry
                        .fill(Role::ControlFill)
                        .child(
                            view::row(Key::indexed("sid-props-used", i as u64))
                                .height(4.0) // style: allow fixed geometry
                                .width(280.0 * used.clamp(0.0, 1.0))
                                .fill(Role::Accent),
                        ),
                );
            }
            line.children(parts)
        });
        let mut parts = vec![head, card(Key::named("sid-props-card"), rows.collect(), cx)];
        let mut foot = Vec::new();
        if self.is_folder() {
            if !self.largest.is_empty() {
                parts.push(view::text(
                    Key::named("sid-props-largest-label"),
                    copy::PROP_LARGEST,
                    text_style(
                        cx,
                        cx.theme.type_scale.caption,
                        Weight::Semibold,
                        Role::TextLo,
                    ),
                ));
                let width = (DialogSize::XWide.width(cx.size.0, cx.theme)
                    - 2.0 * cx.theme.spacing.lg)
                    .max(0.0);
                let height =
                    LARGEST as f32 * cx.theme.metrics.window_row + 2.0 * cx.theme.spacing.sm;
                parts.push(usage_list(
                    Key::named("sid-props-largest"),
                    &self.state,
                    &self.largest,
                    (width, height),
                    copy::USAGE_EMPTY,
                    cx,
                ));
            }
            foot.push(button(
                second_key(),
                copy::USAGE_HEMATITA,
                ButtonKind::Cancel,
                true,
                cx,
            ));
        }
        foot.push(confirm_button(
            cx,
            copy::DIALOG_CLOSE,
            ButtonKind::Main,
            true,
        ));
        let mut actions = view::row(Key::named("sid-props-buttons"))
            .gap(cx.theme.spacing.sm)
            .justify(Justify::End)
            .wrap_items();
        actions = actions.children(foot);
        parts.push(actions);
        view::col(Key::named("sid-props"))
            .gap(cx.theme.spacing.md)
            .children(parts)
    }
}

/// `4,2 MiB · 4403200 bytes`, or `812 bytes` under a KiB.
pub fn size_full_es(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} bytes")
    } else {
        format!("{} · {bytes} bytes", size_es(bytes))
    }
}
