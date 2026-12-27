//! Permisos: «Carpetas y archivos que le has entregado» in a profile's editor: what the document
//! portal lets the application read, the question for it, its refresh and «Retirar».

use std::{sync::Arc, time::Duration};

use calisto_client::{
    Action, CallError, Effect, ErrorCode, Handed, HandedItem, HandedKind, PathMode, ProfileItem,
    Source,
};
use celestina_app::{
    controls::{button, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key};

use crate::{
    copy_profiles as words,
    widgets::{id_of, shorten, style, tilde_under, visible, GLYPH_SHARE},
};

use super::{
    profile::{button_room, lines, person_home, row, section, Piece, Spec, LEAD},
    Change, Kind,
};

/// The first read draws nothing until it takes this long.
pub const SLOW_AFTER: Duration = Duration::from_millis(200);
/// Nothing announces a change, so the list is asked again.
pub const REFRESH_EVERY: Duration = Duration::from_secs(5);
/// The characters a notice shows in the narrowest window: it is one line, cut at its end.
pub const NOTICE_CHARS: usize = 84;
/// Those left for the application's name when the notice also warns.
const NAME_CHARS: usize = 16;

pub fn withdraw_key(id: &str) -> Key {
    Key::indexed("barita-iso-handed", id_of(id))
}

pub fn withdraw_all_key() -> Key {
    Key::named("barita-iso-handed-all")
}

/// A question for what a profile was handed, on its way to a worker.
pub struct HandedJob {
    source: Arc<dyn Source>,
    epoch: u64,
    name: String,
}

impl std::fmt::Debug for HandedJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HandedJob")
            .field("name", &self.name)
            .finish()
    }
}

impl HandedJob {
    /// Asks Calisto. Blocks until it answers: a worker's.
    pub fn run(self) -> HandedAnswer {
        HandedAnswer {
            epoch: self.epoch,
            result: self.source.handed(&self.name),
        }
    }
}

/// What the worker brings back.
#[derive(Debug)]
pub struct HandedAnswer {
    epoch: u64,
    result: Result<Handed, CallError>,
}

/// What is known of the profile shown.
#[derive(Debug, Default)]
pub(super) enum Read {
    #[default]
    Unread,
    Listed(Handed),
    /// The document portal does not answer.
    Silent,
    /// Something else failed before the list was ever read.
    Failed,
    /// Calisto is older than protocol 10: there is no section.
    Unsupported,
}

/// What the notice of a withdrawal needs of the profile it was asked for.
#[derive(Debug, Default)]
pub(super) struct Sent {
    pub(super) running: bool,
    pub(super) home: Option<String>,
}

/// The list of one profile and the question that keeps it fresh.
#[derive(Debug, Default)]
pub(super) struct Shelf {
    name: Option<String>,
    read: Read,
    /// An answer to an earlier epoch is another profile's, or older than a withdrawal.
    epoch: u64,
    asking: bool,
    due: bool,
    /// The first read took long enough to say so.
    slow: bool,
    /// The timer that counts; the earlier ones are ignored.
    timer: u64,
    job: Option<HandedJob>,
    arm: Option<(u64, Duration)>,
    pub(super) sent: Sent,
}

impl Shelf {
    /// Whether [`Shelf::ask`] would do something for `name`.
    pub(super) fn wants(&self, name: &str) -> bool {
        self.name.as_deref() != Some(name) || (self.due && !self.asking)
    }

    /// Takes up the profile `name` and asks for its list when one is due and none is on its way.
    pub(super) fn ask(&mut self, source: &Arc<dyn Source>, name: &str) {
        if self.name.as_deref() != Some(name) {
            self.name = Some(name.to_owned());
            self.read = Read::Unread;
            self.slow = false;
            self.epoch += 1;
            self.due = true;
            self.set_timer(SLOW_AFTER);
        }
        if self.due && !self.asking {
            self.due = false;
            self.asking = true;
            self.job = Some(HandedJob {
                source: Arc::clone(source),
                epoch: self.epoch,
                name: name.to_owned(),
            });
        }
    }

    /// The list has to be read again: the editor was opened or left, or something is withdrawn.
    pub(super) fn again(&mut self) {
        self.epoch += 1;
        self.due = true;
    }

    fn set_timer(&mut self, after: Duration) {
        self.timer += 1;
        self.arm = Some((self.timer, after));
    }

    pub(super) fn answer(&mut self, answer: HandedAnswer) {
        self.asking = false;
        if answer.epoch != self.epoch {
            return;
        }
        match answer.result {
            Ok(handed) => self.read = Read::Listed(handed),
            Err(CallError::Service(error)) if error.code == ErrorCode::Unavailable => {
                self.read = Read::Silent;
            }
            Err(CallError::Incompatible) => {
                self.read = Read::Unsupported;
                return;
            }
            // Anything else says nothing about the list: what was read stays.
            Err(_) if matches!(self.read, Read::Unread) => self.read = Read::Failed,
            Err(_) => {}
        }
        self.set_timer(REFRESH_EVERY);
    }

    pub(super) fn timer(&mut self, generation: u64) {
        if generation != self.timer {
            return;
        }
        if matches!(self.read, Read::Unread) && self.asking {
            self.slow = true;
        } else {
            self.due = true;
        }
    }

    /// The question found no worker: it is asked again in a while.
    pub(super) fn unstarted(&mut self) {
        self.asking = false;
        if matches!(self.read, Read::Unread) {
            self.read = Read::Failed;
        }
        self.set_timer(REFRESH_EVERY);
    }

    pub(super) fn take_job(&mut self) -> Option<HandedJob> {
        self.job.take()
    }

    pub(super) fn take_timer(&mut self) -> Option<(u64, Duration)> {
        self.arm.take()
    }

    /// What «Retirar» or «Retirar todas» of `item` asks, if `key` is one of them. The
    /// list is stale from here.
    pub(super) fn change(&mut self, key: Key, item: &ProfileItem) -> Option<Change> {
        let Read::Listed(handed) = &self.read else {
            return None;
        };
        if self.name.as_deref() != Some(&item.key) {
            return None;
        }
        // «Todas» is every document, the ones the list has no room for included.
        let ids = if key == withdraw_all_key() {
            None
        } else {
            let one = handed.items.iter().find(|i| withdraw_key(&i.id) == key)?;
            Some(vec![one.id.clone()])
        };
        self.sent = Sent {
            running: item.running > 0,
            home: person_home(item).map(str::to_owned),
        };
        self.again();
        Some(Change {
            actions: vec![Action::HandedWithdraw {
                name: item.key.clone(),
                ids,
            }],
            // The notice is written from what Calisto says it took away.
            done: String::new(),
            name: item.name.clone(),
            what: item.name.clone(),
            kind: Kind::Other,
        })
    }

    /// The section of the profile `item`; empty while there is nothing to say.
    pub(super) fn section(
        &self,
        item: &ProfileItem,
        enabled: bool,
        width: f32,
        cx: &ViewCx<'_>,
    ) -> Vec<Piece> {
        if self.name.as_deref() != Some(&item.key) {
            return Vec::new();
        }
        let rows = match &self.read {
            Read::Unread if !self.slow => return Vec::new(),
            Read::Unsupported => return Vec::new(),
            Read::Unread => vec![line("loading", words::HANDED_LOADING, width, cx)],
            Read::Failed => vec![line("failed", words::HANDED_UNREAD, width, cx)],
            Read::Silent => vec![line("silent", words::HANDED_SILENT, width, cx)],
            Read::Listed(handed) if handed.items.is_empty() && handed.more == 0 => {
                vec![line("none", words::HANDED_NONE, width, cx)]
            }
            Read::Listed(handed) => listed(handed, person_home(item), enabled, width, cx),
        };
        section(
            7,
            words::HANDED,
            rows,
            width + 2.0 * spacing::CARD_INSET,
            cx,
        )
        .into()
    }
}

/// A muted line of the card.
fn line(id: &'static str, text: &str, width: f32, cx: &ViewCx<'_>) -> Piece {
    let ink = style(
        cx.theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let inner = width - 2.0 * spacing::MD;
    let height = lines(text, ink.size, inner) * ink.size * 1.45 + 2.0 * spacing::SM;
    let node = view::col(Key::indexed("barita-iso-handed-line", id_of(id)))
        .width(width)
        .height(height)
        .padding_xy(spacing::MD, spacing::SM)
        .child(
            view::text(Key::indexed("barita-iso-handed-text", id_of(id)), text, ink)
                .max_width(inner),
        );
    (node, height)
}

fn listed(
    handed: &Handed,
    home: Option<&str>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> Vec<Piece> {
    let mut out = vec![line("when", words::HANDED_WHEN, width, cx)];
    out.extend(
        handed
            .items
            .iter()
            .map(|item| document(item, home, enabled, width, cx)),
    );
    if handed.more > 0 {
        out.push(line("more", &words::handed_more(handed.more), width, cx));
    }
    if handed.items.len() as u64 + u64::from(handed.more) > 1 {
        let all = button(
            withdraw_all_key(),
            words::WITHDRAW_ALL,
            ButtonKind::Destructive,
            enabled,
            cx,
        );
        let height = celestina_tokens::generated::size::CONTROL_HEIGHT + 2.0 * spacing::SM;
        let node = view::row(Key::named("barita-iso-handed-all-row"))
            .width(width)
            .height(height)
            .padding_xy(spacing::MD, spacing::SM)
            .child(all);
        out.push((node, height));
    }
    out
}

fn document(
    item: &HandedItem,
    home: Option<&str>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> Piece {
    let theme = cx.theme;
    let full = visible(&tilde_under(&item.path, home));
    let trail = button_room(words::WITHDRAW, theme);
    // The row's icon and gaps beside the text. The row wraps as its neighbours do, so only a
    // path that would take more than two lines loses its middle.
    let room = (width - trail - LEAD - 4.0 * spacing::MD).max(1.0);
    let line_holds = (room / (theme.type_scale.row_title * GLYPH_SHARE)) as usize;
    let shown = shorten(&full, (2 * line_holds).max(16));
    let folder = item.kind == HandedKind::Folder;
    let mono = if item.missing {
        words::HANDED_GONE.to_owned()
    } else {
        let kind = match &item.kind {
            HandedKind::File => words::HANDED_FILE,
            HandedKind::Folder => words::HANDED_FOLDER,
            HandedKind::Other(word) => word,
        };
        let mode = if item.mode == PathMode::Ro {
            words::RO
        } else {
            words::RW
        };
        words::path_mono(kind, mode)
    };
    let withdraw = button(
        withdraw_key(&item.id),
        words::WITHDRAW,
        ButtonKind::Normal,
        enabled,
        cx,
    )
    .label(words::withdraw_item(&full));
    row(
        Spec {
            id: id_of(&item.id),
            lead: Some(if folder { "folder" } else { "file-text" }),
            title: &shown,
            mono: Some(&mono),
            trailing: vec![withdraw],
            trail,
            ..Spec::default()
        },
        width,
        theme,
    )
}

/// The notice of a withdrawal, from what Calisto says it took away.
pub(super) fn said(name: &str, effects: &[Effect], sent: &Sent) -> String {
    let paths: Vec<&str> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Handed { path, .. } => Some(path.as_str()),
            _ => None,
        })
        .collect();
    let (name, tail) = if sent.running {
        (shorten(name, NAME_CHARS), words::HANDED_STILL_OPEN)
    } else {
        (name.to_owned(), "")
    };
    let name = name.as_str();
    let said = match paths.as_slice() {
        [one] => {
            let around = words::handed_withdrawn_one(name, "").chars().count();
            let room = NOTICE_CHARS.saturating_sub(around + tail.chars().count());
            let path = visible(&tilde_under(one, sent.home.as_deref()));
            words::handed_withdrawn_one(name, &shorten(&path, room.max(12)))
        }
        all if sent.running => words::handed_withdrawn_open(name, all.len()),
        all => words::handed_withdrawn(name, all.len()),
    };
    said + tail
}

/// How many documents `effects` say are gone.
pub(super) fn gone(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|effect| matches!(effect, Effect::Handed { .. }))
        .count()
}
