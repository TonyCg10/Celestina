//! The properties and file data dialogs on the base modal: their rules, views
//! and the workers that measure, read and write.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use celestina_app::{
    controls::{button, button_with_icon, section_label, text_field, ButtonKind},
    worker::Posts,
    ViewCx,
};
use celestina_core::CancellationToken;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{control, icon, spacing};
use celestina_ui::{view, FieldId, Key, View};
use fluorita_core::{
    CoverBudget, ImageFormat, MediaKind, MetadataCapabilities, MetadataRejected, PrivateFact,
    SaveChoice, TagChange, TagField,
};
use fluorita_engine::{
    judge_metadata, private_facts, read_flac_tags, write_metadata, Bin, Cover, MetadataRequest,
};
use taffy::{AlignItems, FlexWrap, JustifyContent};

use crate::{batch::measure_still, copy, library::detail::ItemDetail};

/// The audio fields' ids, in the order the dialog shows them.
pub const FIELDS: [(FieldId, TagField, &str); 4] = [
    (FieldId(0xF1_0010), TagField::Title, copy::FIELD_TITLE),
    (FieldId(0xF1_0011), TagField::Artist, copy::FIELD_ARTIST),
    (FieldId(0xF1_0012), TagField::Album, copy::FIELD_ALBUM),
    (
        FieldId(0xF1_0013),
        TagField::AlbumArtist,
        copy::FIELD_ALBUM_ARTIST,
    ),
];

/// How much of a file is read to find what it says about itself. Bounded
/// because a mapped folder can be a phone over a slow link.
const PREFIX_BYTES: u64 = 4 * 1024 * 1024;
/// The label column of the properties rows. Token candidate.
const LABEL_WIDTH: f32 = 80.0;

pub fn close_key() -> Key {
    Key::named("fluorita-dialog-close")
}

pub fn copy_key() -> Key {
    Key::named("fluorita-dialog-copy")
}

pub fn replace_key() -> Key {
    Key::named("fluorita-dialog-replace")
}

pub fn cover_key() -> Key {
    Key::named("fluorita-dialog-cover")
}

/// One item's properties; the picture's size arrives from a worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Properties {
    pub path: PathBuf,
    pub detail: ItemDetail,
    pub measures: Option<(u32, u32)>,
}

/// What a file says about itself, as read from the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub tags: [String; 4],
    pub facts: Vec<PrivateFact>,
}

/// An item's file data and the state of the write over it.
#[derive(Clone, Debug)]
pub struct Data {
    pub path: PathBuf,
    pub name: String,
    pub caps: MetadataCapabilities,
    pub read: Option<Read>,
    pub busy: bool,
    pub notice: String,
    /// The tags still to be put in the fields once their nodes exist.
    unfilled: bool,
}

#[derive(Clone, Debug)]
pub enum Dialog {
    Properties(Properties),
    Data(Data),
}

/// A write the dialog asks for.
#[derive(Clone, Debug)]
pub struct WriteJob {
    pub path: PathBuf,
    pub change: TagChange,
    pub strip: Vec<PrivateFact>,
    pub replace: bool,
}

/// What a press in a dialog asks of the window.
#[derive(Clone, Debug)]
pub enum Action {
    Close,
    Write(WriteJob),
    /// Ask the desktop for a cover picture.
    Cover,
}

impl Data {
    /// The dialog for `path`, or the reason it has nothing to show.
    pub fn open(path: &Path) -> Result<Data, &'static str> {
        let kind = MediaKind::classify_path(path).ok_or(copy::NO_METADATA)?;
        let caps = MetadataCapabilities::of(kind, path);
        if caps.format().is_none() {
            return Err(copy::NO_METADATA);
        }
        Ok(Data {
            path: path.to_path_buf(),
            name: fluorita_core::displayed_name(path),
            caps,
            read: None,
            busy: false,
            notice: String::new(),
            unfilled: false,
        })
    }

    pub fn read_only_reason(&self) -> Option<&'static str> {
        (self.caps.shows_tags() && !self.caps.corrects_tags()).then_some(copy::READ_ONLY_CONTAINER)
    }

    /// The file's own words arrived.
    pub fn loaded(&mut self, read: Read) {
        self.read = Some(read);
        self.unfilled = true;
    }

    /// The tags to put in the fields, once.
    pub fn take_fill(&mut self) -> Option<[String; 4]> {
        if !self.unfilled {
            return None;
        }
        self.unfilled = false;
        self.read.as_ref().map(|read| read.tags.clone())
    }

    /// The fields wait for their nodes again.
    pub fn refill(&mut self) {
        self.unfilled = true;
    }

    fn actionable(&self) -> bool {
        !self.busy
            && self.read.is_some()
            && (self.caps.corrects_tags() || self.caps.strips_private_facts())
    }

    pub fn press(&mut self, key: Key, text: &dyn Fn(FieldId) -> String) -> Option<Action> {
        if key == close_key() {
            return (!self.busy).then_some(Action::Close);
        }
        if key == cover_key() {
            return (!self.busy && self.caps.embeds_cover()).then_some(Action::Cover);
        }
        let replace = key == replace_key();
        if !(replace || key == copy_key()) || !self.actionable() {
            return None;
        }
        self.notice.clear();
        let strip = self.read.as_ref().map(|read| read.facts.clone());
        if self.caps.corrects_tags() {
            let mut change = TagChange::new();
            for (id, field, _) in FIELDS {
                if let Err(rejected) = change.set(field, &text(id)) {
                    self.notice = copy::metadata_rejected(rejected).to_owned();
                    return None;
                }
            }
            if let Err(rejected) = judge_metadata(self.caps.format(), &change) {
                self.notice = copy::metadata_rejected(rejected).to_owned();
                return None;
            }
            return Some(self.job(change, Vec::new(), replace));
        }
        let strip = strip.unwrap_or_default();
        if strip.is_empty() {
            copy::NOTHING_CARRIED.clone_into(&mut self.notice);
            return None;
        }
        Some(self.job(TagChange::new(), strip, replace))
    }

    fn job(&mut self, change: TagChange, strip: Vec<PrivateFact>, replace: bool) -> Action {
        self.busy = true;
        Action::Write(WriteJob {
            path: self.path.clone(),
            change,
            strip,
            replace,
        })
    }
}

impl Dialog {
    pub fn path(&self) -> &Path {
        match self {
            Dialog::Properties(properties) => &properties.path,
            Dialog::Data(data) => &data.path,
        }
    }

    /// A press on a button of the dialog; `text` reads a field.
    pub fn press(&mut self, key: Key, text: &dyn Fn(FieldId) -> String) -> Option<Action> {
        match self {
            Dialog::Properties(_) => (key == close_key()).then_some(Action::Close),
            Dialog::Data(data) => data.press(key, text),
        }
    }

    /// Whether Escape or a click outside may close it.
    pub fn dismissable(&self) -> bool {
        !matches!(self, Dialog::Data(data) if data.busy)
    }
}

// Workers

/// What a worker tells the loop about a dialog.
#[derive(Clone, Debug)]
pub enum DialogPost {
    Measured {
        path: PathBuf,
        size: Option<(u32, u32)>,
    },
    Read {
        path: PathBuf,
        read: Read,
    },
    Wrote {
        path: PathBuf,
        notice: String,
        landed: bool,
    },
}

/// A piece of the dialogs' work.
pub enum Job {
    Measure(PathBuf),
    Read(PathBuf, MetadataCapabilities),
    Write(WriteJob),
    /// Embed the picture at `cover` as the front cover of `path`, as a copy.
    Cover {
        path: PathBuf,
        cover: PathBuf,
    },
}

/// Starts `job` on a thread; the notice when it could not start.
pub fn start(
    job: Job,
    bin: &Arc<dyn Bin + Send + Sync>,
    posts: &Posts<DialogPost>,
) -> Result<(), String> {
    let not_started = || copy::WORKER_NOT_STARTED.to_owned();
    let deliver = posts.delivery().ok_or_else(not_started)?;
    let bin = Arc::clone(bin);
    thread::Builder::new()
        .name("fluorita-dialog".to_owned())
        .spawn(move || {
            let post = |post| {
                deliver(post);
            };
            run(job, &*bin, &post);
        })
        .map(|_| ())
        .map_err(|_| not_started())
}

/// Does `job` and tells `post`.
pub fn run(job: Job, bin: &dyn Bin, post: &dyn Fn(DialogPost)) {
    match job {
        Job::Measure(path) => {
            let size = measure_still(&path);
            post(DialogPost::Measured { path, size });
        }
        Job::Read(path, caps) => {
            let read = read_file(&path, caps);
            post(DialogPost::Read { path, read });
        }
        Job::Write(job) => {
            let (notice, landed) =
                write(&job.path, &job.change, &job.strip, None, job.replace, bin);
            post(DialogPost::Wrote {
                path: job.path,
                notice,
                landed,
            });
        }
        Job::Cover { path, cover } => {
            let (notice, landed) = match chosen_cover(&cover) {
                Ok(chosen) => write(&path, &TagChange::new(), &[], Some(&chosen), false, bin),
                Err(notice) => (notice, false),
            };
            post(DialogPost::Wrote {
                path,
                notice,
                landed,
            });
        }
    }
}

fn read_file(path: &Path, caps: MetadataCapabilities) -> Read {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.take(PREFIX_BYTES).read_to_end(&mut bytes);
    }
    let tags = if caps.shows_tags() {
        read_flac_tags(&bytes).unwrap_or_default()
    } else {
        Vec::new()
    };
    let value = |wanted: TagField| {
        tags.iter()
            .find(|(field, _)| *field == wanted)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    };
    Read {
        tags: FIELDS.map(|(_, field, _)| value(field)),
        facts: if caps.strips_private_facts() {
            private_facts(&bytes)
        } else {
            Vec::new()
        },
    }
}

/// A picture the person chose, read and judged, ready to embed.
struct Chosen {
    bytes: Vec<u8>,
    mime: &'static str,
    size: (u32, u32),
}

fn chosen_cover(path: &Path) -> Result<Chosen, String> {
    let bytes = std::fs::metadata(path).map_or(0, |meta| meta.len());
    let measured = measure_still(path);
    let pixels = measured.map(|(w, h)| u64::from(w) * u64::from(h));
    CoverBudget::DEFAULT
        .accepts(path, bytes, pixels)
        .map_err(|rejected| copy::metadata_rejected(rejected).to_owned())?;
    let mime = match ImageFormat::classify_path(path) {
        Some(ImageFormat::Png) => "image/png",
        Some(ImageFormat::Jpeg) => "image/jpeg",
        Some(ImageFormat::Webp) => "image/webp",
        // A picture nothing can name to a player is decoration that never draws.
        _ => return Err(copy::metadata_rejected(MetadataRejected::CoverNotAnImage).to_owned()),
    };
    Ok(Chosen {
        bytes: std::fs::read(path).map_err(|_| copy::COVER_NOT_READ.to_owned())?,
        mime,
        size: measured.unwrap_or_default(),
    })
}

fn write(
    path: &Path,
    change: &TagChange,
    strip: &[PrivateFact],
    cover: Option<&Chosen>,
    replace: bool,
    bin: &dyn Bin,
) -> (String, bool) {
    let request = MetadataRequest {
        source: path,
        tags: change,
        strip,
        cover: cover.map(|chosen| Cover {
            bytes: &chosen.bytes,
            mime: chosen.mime,
            width: chosen.size.0,
            height: chosen.size.1,
        }),
        choice: if replace {
            SaveChoice::Replace
        } else {
            SaveChoice::Copy
        },
        copy_marker: copy::COPY_MARKER,
    };
    match write_metadata(&request, bin, &CancellationToken::new()) {
        Ok(written) => (
            copy::written(
                &fluorita_core::displayed_name(&written.written),
                written.trashed_original.is_some(),
            ),
            true,
        ),
        Err(error) => (error.user_message(), false),
    }
}

// Views

fn style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// The room the card leaves for its content.
fn inner_width(cx: &ViewCx<'_>) -> f32 {
    let card = control::DIALOG_WIDTH.min((cx.size.0 - 2.0 * cx.theme.spacing.lg).max(0.0));
    (card - 2.0 * cx.theme.spacing.lg).max(0.0)
}

fn title(name: &str, cx: &ViewCx<'_>) -> View {
    let style = style(
        cx.theme.type_scale.row_title,
        Weight::Semibold,
        Role::TextHi,
    );
    view::text(Key::named("fluorita-dialog-title"), name, style).max_width(inner_width(cx))
}

fn buttons(children: Vec<View>) -> View {
    let mut row = view::row(Key::named("fluorita-dialog-buttons"))
        .gap(spacing::SM)
        .children(children);
    row.style.justify_content = JustifyContent::FLEX_END;
    // Three buttons are wider than the base card: the last one drops a line.
    row.style.flex_wrap = FlexWrap::Wrap;
    row
}

/// The dialog's content, to sit in the base modal's card.
pub fn view(dialog: &Dialog, cx: &ViewCx<'_>) -> View {
    match dialog {
        Dialog::Properties(properties) => properties_view(properties, cx),
        Dialog::Data(data) => data_view(data, cx),
    }
}

fn properties_view(properties: &Properties, cx: &ViewCx<'_>) -> View {
    let detail = &properties.detail;
    let measures = properties
        .measures
        .map(|(w, h)| copy::measures(w, h))
        .unwrap_or_default();
    let rows = [
        (copy::ROW_KIND, detail.kind.as_str()),
        (copy::ROW_FOLDER, detail.folder.as_str()),
        (copy::ROW_SIZE, detail.size.as_str()),
        (copy::ROW_MEASURES, measures.as_str()),
        (copy::ROW_MODIFIED, detail.modified.as_str()),
        (copy::ROW_DURATION, detail.duration.as_str()),
        (copy::ROW_LOCATION, detail.location.as_str()),
    ];
    let small = cx.theme.type_scale.caption;
    let value_width = (inner_width(cx) - LABEL_WIDTH - spacing::SM).max(0.0);
    let mut col = view::col(Key::named("fluorita-dialog"))
        .gap(spacing::SM)
        .child(title(&detail.name, cx));
    for (index, (label, value)) in rows.into_iter().enumerate() {
        if value.is_empty() {
            continue;
        }
        let mut line = view::row(Key::indexed("fluorita-dialog-row", index as u64))
            .gap(spacing::SM)
            .child(
                view::text(
                    Key::indexed("fluorita-dialog-label", index as u64),
                    label,
                    style(small, Weight::Regular, Role::TextLo),
                )
                .width(LABEL_WIDTH),
            )
            .child(
                view::text(
                    Key::indexed("fluorita-dialog-value", index as u64),
                    value,
                    style(small, Weight::Regular, Role::TextHi),
                )
                .max_width(value_width),
            );
        line.style.align_items = AlignItems::FLEX_START;
        col = col.child(line);
    }
    if !detail.notice.is_empty() {
        col = col.child(
            view::text(
                Key::named("fluorita-dialog-notice"),
                &detail.notice,
                style(small, Weight::Regular, Role::Warning),
            )
            .max_width(inner_width(cx)),
        );
    }
    col.child(buttons(vec![button(
        close_key(),
        copy::CLOSE,
        ButtonKind::Main,
        true,
        cx,
    )]))
}

fn data_view(data: &Data, cx: &ViewCx<'_>) -> View {
    let small = cx.theme.type_scale.caption;
    let note = |name: &'static str, words: &str, role: Role| {
        view::text(Key::named(name), words, style(small, Weight::Regular, role))
            .max_width(inner_width(cx))
    };
    let mut col = view::col(Key::named("fluorita-dialog"))
        .gap(spacing::SM)
        .child(title(&data.name, cx));
    if data.caps.shows_tags() {
        let editable = data.caps.corrects_tags() && !data.busy && data.read.is_some();
        for (index, (id, _, label)) in FIELDS.into_iter().enumerate() {
            let key = Key::indexed("fluorita-dialog-field", index as u64);
            col = col
                .child(section_label(
                    Key::indexed("fluorita-dialog-field-label", index as u64),
                    label,
                    cx,
                ))
                .child(text_field(key, id, "", None, editable, cx));
        }
        if let Some(reason) = data.read_only_reason() {
            col = col.child(note("fluorita-dialog-reason", reason, Role::TextLo));
        }
    }
    if data.caps.strips_private_facts() {
        col = col.child(note("fluorita-dialog-carries", copy::CARRIES, Role::TextLo));
        let facts = data.read.as_ref().map(|read| read.facts.as_slice());
        match facts {
            Some([]) => {
                col = col.child(note(
                    "fluorita-dialog-none",
                    copy::CARRIES_NOTHING,
                    Role::TextHi,
                ))
            }
            Some(facts) => {
                for (index, fact) in facts.iter().enumerate() {
                    let (glyph, words) = copy::private_fact(*fact);
                    let mut line = view::row(Key::indexed("fluorita-dialog-fact", index as u64))
                        .gap(spacing::SM)
                        .child(
                            view::icon(
                                Key::indexed("fluorita-dialog-fact-glyph", index as u64),
                                glyph,
                                icon::SM,
                            )
                            .tint(Role::TextLo),
                        )
                        .child(view::text(
                            Key::indexed("fluorita-dialog-fact-text", index as u64),
                            words,
                            style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
                        ));
                    line.style.align_items = AlignItems::CENTER;
                    col = col.child(line);
                }
            }
            None => {}
        }
    }
    if !data.notice.is_empty() {
        col = col.child(note("fluorita-dialog-notice", &data.notice, Role::Warning));
    }
    if data.caps.embeds_cover() {
        col = col.child(button_with_icon(
            cover_key(),
            "image",
            copy::CHOOSE_COVER,
            ButtonKind::Cancel,
            !data.busy,
            cx,
        ));
    }
    let can = data.actionable();
    col.child(buttons(vec![
        button(close_key(), copy::CLOSE, ButtonKind::Cancel, !data.busy, cx),
        button(replace_key(), copy::REPLACE, ButtonKind::Normal, can, cx),
        button(copy_key(), copy::SAVE_COPY, ButtonKind::Main, can, cx),
    ]))
}
