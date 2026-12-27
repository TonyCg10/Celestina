//! Adding a source: the user's own release sources, read from and appended to
//! `catalogue.toml`, and the dialog that asks for a new one.

use std::path::Path;

use celestina_app::{
    controls::{button, segmented, text_field, ButtonKind},
    modal::{sized, DialogSize},
    AppCx, ViewCx,
};
use celestina_core::atomic_file;
use celestina_paint::{Role, Weight};
use celestina_ui::{view, FieldId, Justify, Key, View};
use pirita_core::catalogue::{
    self, append_source, ChecksumKind, Family, Forge, Glob, Kind, Source, SourceError,
    MAX_USER_TOML,
};

use super::{runners::Msg, ui, Message, Pirita};
use crate::copy;

pub const NAME_FIELD: FieldId = FieldId(0x5049_5210);
pub const REPO_FIELD: FieldId = FieldId(0x5049_5211);
pub const ASSET_FIELD: FieldId = FieldId(0x5049_5212);
pub const CHECKSUM_FIELD: FieldId = FieldId(0x5049_5213);

/// What a person can add, in the order of the kind picker.
pub const KINDS: [Kind; 6] = [
    Kind::Runner(Family::Proton),
    Kind::Runner(Family::Wine),
    Kind::Dxvk,
    Kind::Vkd3d,
    Kind::Nvapi,
    Kind::LatencyFlex,
];
const KIND_LABELS: [&str; 6] = [
    copy::ORIGIN_KIND_PROTON,
    copy::ORIGIN_KIND_WINE,
    copy::ORIGIN_KIND_DXVK,
    copy::ORIGIN_KIND_VKD3D,
    copy::ORIGIN_KIND_NVAPI,
    copy::ORIGIN_KIND_LATENCYFLEX,
];

/// The open dialog: which kind is picked and what the last try got wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Modal {
    pub kind: usize,
    pub error: Option<&'static str>,
    /// A save is on its way: another press waits for its answer.
    pub saving: bool,
}

impl Modal {
    /// A dialog that starts on the first runner kind, or on DXVK for the components page.
    pub fn new(runners: bool) -> Self {
        Self {
            kind: if runners { 0 } else { 2 },
            error: None,
            saving: false,
        }
    }
}

pub fn add_key() -> Key {
    Key::named("pirita-origin-add")
}
pub fn kind_key() -> Key {
    Key::named("pirita-origin-kind")
}
pub fn cancel_key() -> Key {
    Key::named("pirita-origin-cancel")
}
pub fn save_key() -> Key {
    Key::named("pirita-origin-save")
}

/// The source the fields describe. A checksum pattern that names `sha256`
/// is read as SHA-256, any other as SHA-512 (what the shipped sources use).
pub fn build_source(
    kind: usize,
    name: &str,
    repo: &str,
    asset: &str,
    checksum: &str,
) -> Option<Source> {
    let checksum = checksum.trim();
    Some(Source {
        name: name.trim().to_owned(),
        kind: *KINDS.get(kind)?,
        forge: Forge::Github,
        repo: repo.trim().to_owned(),
        asset: Glob::new(asset.trim()),
        checksum: (!checksum.is_empty()).then(|| Glob::new(checksum)),
        checksum_kind: if checksum.to_ascii_lowercase().contains("sha256") {
            ChecksumKind::Sha256
        } else {
            ChecksumKind::Sha512
        },
        source_tarball: false,
    })
}

/// The words under a source's name: where it comes from and how it is checked.
pub fn source_detail(source: &Source) -> String {
    let sum = source
        .checksum
        .as_ref()
        .map(|_| match source.checksum_kind {
            ChecksumKind::Sha512 => "sha512",
            ChecksumKind::Sha256 => "sha256",
        });
    let forge = match source.forge {
        Forge::Github => "github.com",
        Forge::Gitlab => "gitlab.com",
    };
    copy::source_line(forge, &source.repo, sum)
}

/// The words for a refused source.
pub fn error_text(error: &SourceError) -> &'static str {
    match error {
        SourceError::EmptyName => copy::ORIGIN_ERR_NAME,
        SourceError::DuplicateName(_) => copy::ORIGIN_ERR_TAKEN,
        SourceError::BadRepo | SourceError::UnsupportedForge => copy::ORIGIN_ERR_REPO,
        SourceError::BadPattern("checksum") => copy::ORIGIN_ERR_CHECKSUM,
        SourceError::BadPattern(_) => copy::ORIGIN_ERR_ASSET,
        SourceError::NotKept | SourceError::Catalogue(_) | SourceError::Write(_) => {
            copy::ORIGIN_ERR_WRITE
        }
    }
}

/// The shipped sources with the user's file merged in; `true` when the file
/// exists but could not be used, in which case only the shipped ones return.
pub fn read_sources(path: &Path) -> (Vec<Source>, bool) {
    let text = match atomic_file::read_bounded(path, MAX_USER_TOML as u64) {
        Ok(Some(bytes)) => String::from_utf8(bytes).ok(),
        Ok(None) => return (catalogue::defaults(), false),
        Err(_) => None,
    };
    match text.and_then(|t| catalogue::merge_checked(catalogue::defaults(), &t).ok()) {
        Some((sources, left_out)) => (sources, left_out > 0),
        None => (catalogue::defaults(), true),
    }
}

/// Appends `source` to the file at `path` (temp file and rename; the folder
/// is created) and returns the sources as they now read.
///
/// # Errors
///
/// The refusal's words, ready to show.
pub fn add_source(path: &Path, source: &Source) -> Result<Vec<Source>, &'static str> {
    let existing = match atomic_file::read_bounded(path, MAX_USER_TOML as u64) {
        Ok(Some(bytes)) => String::from_utf8(bytes).map_err(|_| copy::ORIGIN_ERR_WRITE)?,
        Ok(None) => String::new(),
        Err(_) => return Err(copy::ORIGIN_ERR_WRITE),
    };
    let text = append_source(&existing, source).map_err(|e| error_text(&e))?;
    // A directory that failed to sync still holds the new file: that is saved.
    let _published =
        atomic_file::replace_private(path, text.as_bytes()).map_err(|_| copy::ORIGIN_ERR_WRITE)?;
    catalogue::merge(catalogue::defaults(), &text).map_err(|_| copy::ORIGIN_ERR_WRITE)
}

/// The dialog that asks for a source.
pub fn modal(cx: &ViewCx<'_>, state: &Modal) -> View {
    let scale = &cx.theme.type_scale;
    let mut body = view::col(Key::named("pirita-origin-body"))
        .gap(cx.theme.spacing.md)
        .child(
            ui::text(
                Key::named("pirita-origin-title"),
                copy::ORIGIN_TITLE,
                scale.title,
                Weight::Semibold,
                Role::TextHi,
            )
            .wrap(),
        )
        .child(segmented(kind_key(), &KIND_LABELS, state.kind, cx));
    for (key, field, placeholder) in [
        ("pirita-origin-name", NAME_FIELD, copy::ORIGIN_NAME),
        ("pirita-origin-repo", REPO_FIELD, copy::ORIGIN_REPO),
        ("pirita-origin-asset", ASSET_FIELD, copy::ORIGIN_ASSET),
        (
            "pirita-origin-checksum",
            CHECKSUM_FIELD,
            copy::ORIGIN_CHECKSUM,
        ),
    ] {
        body = body.child(text_field(
            Key::named(key),
            field,
            placeholder,
            None,
            true,
            cx,
        ));
    }
    if let Some(error) = state.error {
        body = body.child(ui::text(
            Key::named("pirita-origin-error"),
            error,
            scale.row_secondary,
            Weight::Regular,
            Role::Danger,
        ));
    }
    body = body.child(
        view::row(Key::named("pirita-origin-buttons"))
            .gap(cx.theme.spacing.sm)
            .justify(Justify::End)
            .child(button(
                cancel_key(),
                copy::CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ))
            .child(button(save_key(), copy::SAVE, ButtonKind::Main, true, cx)),
    );
    sized(DialogSize::XWide, body)
}

impl Pirita {
    /// Reads the user's catalogue on a worker; the shipped sources stay until it answers.
    pub(super) fn sources_read(&self) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        self.spawn("pirita-sources", move |post| {
            let (sources, unreadable) = read_sources(&dirs.catalogue);
            let _ = post(Message::Catalogue(Msg::Sources {
                sources,
                unreadable,
            }));
        });
    }

    /// A click on the plate's button or in the dialog; whether it was one of theirs.
    pub(super) fn origin_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) -> bool {
        if key == add_key() {
            let runners = matches!(self.page(), super::nav::Page::Runners);
            self.catalog.origin = Some(Modal::new(runners));
            for field in [NAME_FIELD, REPO_FIELD, ASSET_FIELD, CHECKSUM_FIELD] {
                cx.set_field_text(field, "");
            }
            cx.focus(Key::named("pirita-origin-name"));
            return true;
        }
        let Some(state) = self.catalog.origin.as_mut() else {
            return false;
        };
        if key == cancel_key() {
            self.catalog.origin = None;
        } else if key == save_key() {
            self.origin_save(cx);
        } else if let Some(index) =
            (0..KINDS.len()).find(|i| celestina_app::controls::segment_key(&kind_key(), *i) == key)
        {
            state.kind = index;
        } else {
            return false;
        }
        true
    }

    fn origin_save(&mut self, cx: &mut AppCx<'_>) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        let Some(kind) = self
            .catalog
            .origin
            .as_ref()
            .filter(|m| !m.saving)
            .map(|m| m.kind)
        else {
            return;
        };
        let text = |field| cx.field_text(field).unwrap_or_default().to_owned();
        let source = build_source(
            kind,
            &text(NAME_FIELD),
            &text(REPO_FIELD),
            &text(ASSET_FIELD),
            &text(CHECKSUM_FIELD),
        );
        let Some(source) = source else {
            return;
        };
        if let Err(error) = catalogue::validate_source(&source) {
            if let Some(modal) = self.catalog.origin.as_mut() {
                modal.error = Some(error_text(&error));
            }
            return;
        }
        let started = self.spawn("pirita-origin", move |post| {
            let result = add_source(&dirs.catalogue, &source);
            let _ = post(Message::Catalogue(Msg::SourceAdded(result)));
        });
        if let Some(modal) = self.catalog.origin.as_mut() {
            modal.saving = started;
            if !started {
                modal.error = Some(copy::ORIGIN_ERR_WRITE);
            }
        }
    }
}
