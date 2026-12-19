//! The compress dialog: the archive's name, ZIP or TAR.GZ, and a line that says what
//! each format keeps. The suggested name follows the format until the person
//! types.

use std::ffi::OsString;
use std::path::PathBuf;

use celestina_app::{
    controls::{segment_key, segmented, text_field, ButtonKind},
    FieldId, Key, ViewCx,
};
use celestina_paint::Role;
use celestina_ui::View;

use super::{
    buttons, cancel_button, cancel_key, column, confirm_button, confirm_key, heading, paragraph,
    Answer, Confirmed, FIELD_NAME,
};
use crate::copy;

pub fn field_key() -> Key {
    Key::named("sid-compress-field")
}

pub fn format_key() -> Key {
    Key::named("sid-compress-format")
}

/// The key of segment `index` of the format control.
pub fn format_key_segment(index: usize) -> Key {
    segment_key(&format_key(), index)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    TarGz,
}

impl ArchiveFormat {
    pub fn extension(self) -> &'static str {
        match self {
            ArchiveFormat::Zip => ".zip",
            ArchiveFormat::TarGz => ".tar.gz",
        }
    }
}

#[derive(Debug)]
pub struct CompressDialog {
    sources: Vec<PathBuf>,
    existing: Vec<OsString>,
    format: ArchiveFormat,
    name: String,
    /// The person typed: the name stops following the format.
    typed: bool,
}

impl CompressDialog {
    pub fn new(sources: Vec<PathBuf>, existing: Vec<OsString>) -> CompressDialog {
        let mut dialog = CompressDialog {
            sources,
            existing,
            format: ArchiveFormat::Zip,
            name: String::new(),
            typed: false,
        };
        dialog.name = dialog.suggestion();
        dialog
    }

    pub fn format(&self) -> ArchiveFormat {
        self.format
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn count(&self) -> usize {
        self.sources.len()
    }

    /// The folder the archive lands in: the one holding the first entry.
    fn target_dir(&self) -> PathBuf {
        self.sources
            .first()
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .unwrap_or_default()
    }

    /// The selection's common stem: the entry's name, or the folder's, or
    /// the word for a selection at the root.
    fn stem(&self) -> String {
        match self.sources.as_slice() {
            [one] => one
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            _ => self
                .target_dir()
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| copy::COMPRESS_ROOT_STEM.to_owned()),
        }
    }

    /// The stem and the format's extension, made new when a file has it.
    pub fn suggestion(&self) -> String {
        let stem = self.stem();
        let ext = self.format.extension();
        let taken = |name: &str| {
            self.existing
                .iter()
                .any(|e| e.as_encoded_bytes() == name.as_bytes())
        };
        let first = format!("{stem}{ext}");
        if !taken(&first) {
            return first;
        }
        (1..)
            .map(|n| format!("{}{ext}", copy::compress_taken(&stem, n)))
            .find(|name| !taken(name))
            .unwrap_or(first)
    }

    pub fn set_format(&mut self, format: ArchiveFormat) {
        self.format = format;
        if !self.typed {
            self.name = self.suggestion();
        }
    }

    pub fn set_name(&mut self, text: &str) {
        self.typed = true;
        self.name = text.to_owned();
    }

    pub fn help(&self) -> &'static str {
        match self.format {
            ArchiveFormat::Zip => copy::COMPRESS_HELP_ZIP,
            ArchiveFormat::TarGz => copy::COMPRESS_HELP_TARGZ,
        }
    }

    pub fn press(&mut self, key: Key) -> Answer {
        if key == cancel_key() {
            return Answer::Close;
        }
        if key == segment_key(&format_key(), 0) {
            self.set_format(ArchiveFormat::Zip);
            return Answer::Stay;
        }
        if key == segment_key(&format_key(), 1) {
            self.set_format(ArchiveFormat::TarGz);
            return Answer::Stay;
        }
        if key != confirm_key() || self.name.is_empty() {
            return Answer::Stay;
        }
        Answer::Confirm(Confirmed::Compress {
            sources: self.sources.clone(),
            into: self.target_dir(),
            name: self.name.clone(),
            format: self.format,
        })
    }

    pub fn typed(&mut self, id: FieldId, text: &str) {
        if id == FIELD_NAME && text != self.name {
            self.set_name(text);
        }
    }

    pub fn fill(&self) -> Vec<(FieldId, String)> {
        vec![(FIELD_NAME, self.name.clone())]
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let chosen = match self.format {
            ArchiveFormat::Zip => 0,
            ArchiveFormat::TarGz => 1,
        };
        column(
            "sid-compress",
            vec![
                heading(
                    cx,
                    "sid-compress-title",
                    &copy::compress_title(self.count()),
                ),
                text_field(
                    field_key(),
                    FIELD_NAME,
                    copy::COMPRESS_NAME_LABEL,
                    None,
                    true,
                    cx,
                ),
                segmented(
                    format_key(),
                    &[copy::COMPRESS_FORMAT_ZIP, copy::COMPRESS_FORMAT_TARGZ],
                    chosen,
                    cx,
                ),
                paragraph(cx, "sid-compress-help", self.help(), Role::TextLo),
                buttons(
                    "sid-compress-buttons",
                    vec![
                        cancel_button(cx, copy::DIALOG_CANCEL),
                        confirm_button(
                            cx,
                            copy::COMPRESS_VERB,
                            ButtonKind::Main,
                            !self.name.is_empty(),
                        ),
                    ],
                ),
            ],
        )
    }
}
