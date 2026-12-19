//! The format dialog: the five file systems with their hints, the volume's name
//! judged by the file system's own rule, two switches and the warning that
//! stands for the confirmation. The rules are `siderita/src/drives.rs`'s
//! (`label_error`, `size_error`), kept pure; the UDisks2 side is a later chunk.

use celestina_app::{
    controls::{check_capsule, text_field, ButtonKind},
    FieldId, Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{radius, spacing};
use celestina_ui::{view, View};

use super::{
    buttons, cancel_button, cancel_key, column, confirm_button, confirm_key, heading, paragraph,
    size_es, text_style, Answer, Confirmed, FIELD_LABEL,
};
use crate::copy;

pub fn field_key() -> Key {
    Key::named("sid-format-label")
}

pub fn fs_key(index: usize) -> Key {
    Key::indexed("sid-format-fs", index as u64)
}

pub fn quick_key() -> Key {
    Key::named("sid-format-quick")
}

pub fn whole_key() -> Key {
    Key::named("sid-format-whole")
}

const MIB: u64 = 1024 * 1024;
/// mkfs.fat refuses `-F 32` below this.
const FAT32_MIN: u64 = 64 * MIB;
/// Where the one partition of a wiped disk starts.
const PARTITION_OFFSET: u64 = MIB;
const FAT_FORBIDDEN: &str = "*?.,;:/\\|+=<>[]\"";
/// The upper half of code page 850, which FAT labels are written in.
const CP850_HIGH: &str = "\u{c7}\u{fc}\u{e9}\u{e2}\u{e4}\u{e0}\u{e5}\u{e7}\u{ea}\u{eb}\u{e8}\u{ef}\u{ee}\u{ec}\u{c4}\u{c5}\u{c9}\u{e6}\u{c6}\u{f4}\u{f6}\u{f2}\u{fb}\u{f9}\u{ff}\u{d6}\u{dc}\u{f8}\u{a3}\u{d8}\u{d7}\u{192}\u{e1}\u{ed}\u{f3}\u{fa}\u{f1}\u{d1}\u{aa}\u{ba}\u{bf}\u{ae}\u{ac}\u{bd}\u{bc}\u{a1}\u{ab}\u{bb}\u{2591}\u{2592}\u{2593}\u{2502}\u{2524}\u{c1}\u{c2}\u{c0}\u{a9}\u{2563}\u{2551}\u{2557}\u{255d}\u{a2}\u{a5}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\u{e3}\u{c3}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{a4}\u{f0}\u{d0}\u{ca}\u{cb}\u{c8}\u{131}\u{cd}\u{ce}\u{cf}\u{2518}\u{250c}\u{2588}\u{2584}\u{a6}\u{cc}\u{2580}\u{d3}\u{df}\u{d4}\u{d2}\u{f5}\u{d5}\u{b5}\u{fe}\u{de}\u{da}\u{db}\u{d9}\u{fd}\u{dd}\u{af}\u{b4}\u{ad}\u{b1}\u{2017}\u{be}\u{b6}\u{a7}\u{f7}\u{b8}\u{b0}\u{a8}\u{b7}\u{b9}\u{b3}\u{b2}\u{25a0}\u{a0}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsKind {
    ExFat,
    Fat32,
    Ntfs,
    Ext4,
    Btrfs,
}

impl FsKind {
    pub const ALL: [FsKind; 5] = [
        FsKind::ExFat,
        FsKind::Fat32,
        FsKind::Ntfs,
        FsKind::Ext4,
        FsKind::Btrfs,
    ];

    /// The name UDisks2 knows it by.
    pub fn udisks(self) -> &'static str {
        match self {
            FsKind::ExFat => "exfat",
            FsKind::Fat32 => "vfat",
            FsKind::Ntfs => "ntfs",
            FsKind::Ext4 => "ext4",
            FsKind::Btrfs => "btrfs",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FsKind::ExFat => "exFAT",
            FsKind::Fat32 => "FAT32",
            FsKind::Ntfs => "NTFS",
            FsKind::Ext4 => "ext4",
            FsKind::Btrfs => "btrfs",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            FsKind::ExFat => copy::FORMAT_HINT_EXFAT,
            FsKind::Fat32 => copy::FORMAT_HINT_FAT32,
            FsKind::Ntfs => copy::FORMAT_HINT_NTFS,
            FsKind::Ext4 => copy::FORMAT_HINT_EXT4,
            FsKind::Btrfs => copy::FORMAT_HINT_BTRFS,
        }
    }
}

/// What the app knows of the volume the dialog would erase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatTarget {
    /// The id the menu named it by.
    pub device: String,
    /// The name shown in the title.
    pub name: String,
    /// The node: `/dev/sdb1`.
    pub node: String,
    pub capacity: u64,
    /// The disk it sits on and its size; `None` when unknown.
    pub disk: Option<(String, u64)>,
    /// The label it has now.
    pub label: String,
}

#[derive(Debug)]
pub struct FormatDialog {
    target: FormatTarget,
    fs: FsKind,
    label: String,
    quick: bool,
    whole: bool,
    present: bool,
    changed: bool,
    busy: bool,
}

impl FormatDialog {
    pub fn new(target: FormatTarget) -> FormatDialog {
        FormatDialog {
            label: target.label.clone(),
            target,
            fs: FsKind::ExFat,
            quick: true,
            whole: false,
            present: true,
            changed: false,
            busy: false,
        }
    }

    /// The device node the dialog was opened on.
    pub fn device(&self) -> &str {
        &self.target.device
    }

    pub fn fs(&self) -> FsKind {
        self.fs
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn set_fs(&mut self, fs: FsKind) {
        self.fs = fs;
        self.label = normalized(fs, &self.label);
    }

    /// The label as typed; FAT32 keeps it in capitals.
    pub fn set_label(&mut self, text: &str) {
        self.label = normalized(self.fs, text);
    }

    pub fn set_whole(&mut self, on: bool) {
        self.whole = on && self.target.disk.is_some();
    }

    pub fn set_quick(&mut self, on: bool) {
        self.quick = on;
    }

    /// The drive went away while the dialog was open.
    pub fn set_present(&mut self, present: bool) {
        self.present = present;
    }

    /// Its file system's identity changed since the dialog opened.
    pub fn set_changed(&mut self, changed: bool) {
        self.changed = changed;
    }

    /// Another volume job is running.
    pub fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
    }

    /// The size the new file system gets.
    fn target_size(&self) -> u64 {
        match (&self.target.disk, self.whole) {
            (Some((_, size)), true) => size.saturating_sub(PARTITION_OFFSET),
            _ => self.target.capacity,
        }
    }

    pub fn too_small(&self) -> bool {
        self.fs == FsKind::Fat32 && self.target_size() < FAT32_MIN
    }

    /// Why the label cannot name the new file system; shown under the field.
    pub fn label_error(&self) -> Option<String> {
        label_error(self.fs, &self.label)
    }

    /// The line over the buttons: the warning, or what changed.
    pub fn warning(&self) -> String {
        if !self.present {
            return copy::FORMAT_GONE.to_owned();
        }
        if self.changed {
            return copy::FORMAT_CHANGED.to_owned();
        }
        match (&self.target.disk, self.whole) {
            (Some((node, size)), true) => copy::format_warning(node, &size_es(*size)),
            _ => copy::format_warning(&self.target.node, &size_es(self.target.capacity)),
        }
    }

    pub fn can_format(&self) -> bool {
        self.present
            && !self.changed
            && !self.busy
            && !self.too_small()
            && self.label_error().is_none()
    }

    pub fn press(&mut self, key: Key) -> Answer {
        if key == cancel_key() {
            return Answer::Close;
        }
        if key == quick_key() {
            self.quick = !self.quick;
            return Answer::Stay;
        }
        if key == whole_key() {
            let on = !self.whole;
            self.set_whole(on);
            return Answer::Stay;
        }
        if let Some(fs) = FsKind::ALL
            .iter()
            .enumerate()
            .find_map(|(i, fs)| (fs_key(i) == key).then_some(*fs))
        {
            self.set_fs(fs);
            return Answer::Stay;
        }
        if key != confirm_key() || !self.can_format() {
            return Answer::Stay;
        }
        Answer::Confirm(Confirmed::Format {
            device: self.target.device.clone(),
            fs: self.fs,
            label: self.label.clone(),
            quick: self.quick,
            whole_disk: self.whole,
        })
    }

    pub fn typed(&mut self, id: FieldId, text: &str) {
        if id == FIELD_LABEL {
            self.set_label(text);
        }
    }

    pub fn fill(&self) -> Vec<(FieldId, String)> {
        vec![(FIELD_LABEL, self.label.clone())]
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let size = cx.theme.type_scale.row_secondary;
        let mut parts = vec![
            heading(
                cx,
                "sid-format-title",
                &copy::format_title(&self.target.name),
            ),
            paragraph(
                cx,
                "sid-format-capacity",
                &copy::format_capacity(&size_es(self.target.capacity)),
                Role::TextLo,
            ),
        ];
        let rows = FsKind::ALL.iter().enumerate().map(|(i, fs)| {
            let chosen = *fs == self.fs;
            let weight = if chosen {
                Weight::Semibold
            } else {
                Weight::Regular
            };
            let mut row = view::col(fs_key(i))
                .padding_xy(spacing::MD, spacing::SM)
                .radius(radius::SM)
                .interactive()
                .focusable()
                .children([
                    view::text(
                        Key::indexed("sid-format-fs-name", i as u64),
                        fs.name(),
                        text_style(cx, cx.theme.type_scale.body, weight, Role::TextHi),
                    ),
                    view::text(
                        Key::indexed("sid-format-fs-hint", i as u64),
                        fs.hint(),
                        text_style(cx, size, Weight::Regular, Role::TextLo),
                    ),
                ]);
            if chosen {
                row = row.fill(Role::AccentSoft);
            }
            row
        });
        parts.push(view::col(Key::named("sid-format-list")).children(rows));
        if self.too_small() {
            parts.push(paragraph(
                cx,
                "sid-format-small",
                copy::FORMAT_TOO_SMALL,
                Role::DangerInk,
            ));
        }
        let error = self.label_error();
        parts.push(paragraph(
            cx,
            "sid-format-name-label",
            copy::FORMAT_NAME_LABEL,
            Role::TextLo,
        ));
        parts.push(text_field(
            field_key(),
            FIELD_LABEL,
            "",
            error.as_deref(),
            true,
            cx,
        ));
        parts.push(self.switch(
            cx,
            "sid-format-quick-row",
            "sid-format-quick-text",
            quick_key(),
            copy::FORMAT_QUICK,
            self.quick,
            true,
        ));
        parts.push(self.switch(
            cx,
            "sid-format-whole-row",
            "sid-format-whole-text",
            whole_key(),
            copy::FORMAT_WHOLE,
            self.whole,
            self.target.disk.is_some(),
        ));
        parts.push(paragraph(
            cx,
            "sid-format-warning",
            &self.warning(),
            Role::DangerInk,
        ));
        parts.push(buttons(
            "sid-format-buttons",
            vec![
                cancel_button(cx, copy::DIALOG_CANCEL),
                confirm_button(
                    cx,
                    copy::FORMAT_VERB,
                    ButtonKind::Destructive,
                    self.can_format(),
                ),
            ],
        ));
        column("sid-format", parts)
    }

    fn switch(
        &self,
        cx: &ViewCx<'_>,
        name: &'static str,
        text_name: &'static str,
        key: Key,
        label: &str,
        on: bool,
        enabled: bool,
    ) -> View {
        let mut row = view::row(Key::named(name)).gap(spacing::SM);
        row.style.align_items = taffy::AlignItems::CENTER;
        row.children([
            view::text(
                Key::named(text_name),
                label,
                text_style(cx, cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
            )
            .grow(),
            check_capsule(key, on, enabled, cx),
        ])
    }
}

fn normalized(fs: FsKind, label: &str) -> String {
    if fs == FsKind::Fat32 {
        label.to_uppercase()
    } else {
        label.to_owned()
    }
}

fn in_cp850(c: char) -> bool {
    (' '..='~').contains(&c) || CP850_HIGH.contains(c)
}

/// Why `label` cannot name a `fs` volume, or `None`. The empty label is
/// always allowed (the volume is left unnamed).
pub fn label_error(fs: FsKind, label: &str) -> Option<String> {
    let label = normalized(fs, label);
    match fs {
        FsKind::Fat32 => {
            if let Some(bad) = label.chars().find(|c| FAT_FORBIDDEN.contains(*c)) {
                return Some(copy::label_fat_forbidden(bad));
            }
            if let Some(bad) = label.chars().find(|c| !in_cp850(*c)) {
                return Some(copy::label_fat_latin(bad));
            }
            (label.chars().count() > 11).then(|| copy::LABEL_FAT_LONG.to_owned())
        }
        FsKind::ExFat => {
            (label.encode_utf16().count() > 15).then(|| copy::LABEL_EXFAT_LONG.to_owned())
        }
        FsKind::Ntfs => {
            (label.encode_utf16().count() > 32).then(|| copy::LABEL_NTFS_LONG.to_owned())
        }
        FsKind::Ext4 => (label.len() > 16).then(|| copy::LABEL_EXT4_LONG.to_owned()),
        FsKind::Btrfs => (label.len() > 255).then(|| copy::LABEL_BTRFS_LONG.to_owned()),
    }
}
