//! One item on show: which fields it has, the plain ones read on opening, secrets only on `"Mostrar"` or `"Copiar"`.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::{
    super::items::{Field, ItemKind, Meta},
    fresh, ItemJob, Job, Menu, Out, Place, Text, Want, REVEAL_FOR,
};

/// How long the one-time code shown at `unix_secs` still counts, of its 30 s.
pub fn totp_left(unix_secs: u64) -> u64 {
    30 - unix_secs % 30
}

pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// One secret of the detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Field(Field),
    /// An old password, 0 the latest.
    History(u32),
}

/// The values a type has, in the order shown. `uris` are apart.
pub(super) fn fields_of(kind: ItemKind) -> &'static [Field] {
    use Field as F;
    match kind {
        ItemKind::Login => &[F::Username, F::Password, F::Totp, F::Notes],
        ItemKind::Note => &[F::Notes],
        ItemKind::Card => &[
            F::CardholderName,
            F::Brand,
            F::Number,
            F::ExpMonth,
            F::ExpYear,
            F::Code,
            F::Notes,
        ],
        ItemKind::Identity => &[
            F::Title,
            F::FirstName,
            F::MiddleName,
            F::LastName,
            F::Username,
            F::Company,
            F::Ssn,
            F::PassportNumber,
            F::LicenseNumber,
            F::Email,
            F::Phone,
            F::Address1,
            F::Address2,
            F::Address3,
            F::City,
            F::State,
            F::PostalCode,
            F::Country,
            F::Notes,
        ],
        ItemKind::SshKey => &[F::PublicKey, F::Fingerprint, F::PrivateKey, F::Notes],
    }
}

pub(super) fn is_secret(field: Field) -> bool {
    use Field as F;
    matches!(
        field,
        F::Password
            | F::Totp
            | F::Notes
            | F::Number
            | F::Code
            | F::Ssn
            | F::PassportNumber
            | F::LicenseNumber
            | F::PrivateKey
    )
}

pub(super) struct Detail {
    pub id: String,
    pub meta: Option<Meta>,
    /// The values that are no secret, as they arrive.
    plain: Vec<(Field, Text)>,
    queue: Vec<Field>,
    revealed: Vec<(Slot, Text, Instant)>,
}

impl Detail {
    fn new(id: String) -> Self {
        Self {
            id,
            meta: None,
            plain: Vec::new(),
            queue: Vec::new(),
            revealed: Vec::new(),
        }
    }

    pub fn hide(&mut self, slot: Slot) {
        self.revealed.retain(|(s, ..)| *s != slot);
    }

    pub fn hide_all(&mut self) {
        self.revealed.clear();
    }

    pub fn expire(&mut self, now: Instant) {
        self.revealed.retain(|(.., at)| fresh(*at, now));
    }

    pub fn first_shown(&self) -> Option<Instant> {
        self.revealed.iter().map(|(.., at)| *at).min()
    }

    fn value(&self, slot: Slot) -> Option<&Text> {
        let revealed = self
            .revealed
            .iter()
            .find(|(s, ..)| *s == slot)
            .map(|(_, v, _)| v);
        revealed.or_else(|| match slot {
            Slot::Field(field) => self.plain.iter().find(|(f, _)| *f == field).map(|(_, v)| v),
            Slot::History(_) => None,
        })
    }

    fn secret_custom(&self, n: u32) -> bool {
        let custom = self.meta.as_ref().and_then(|m| m.custom.get(n as usize));
        custom.is_none_or(|c| c.hidden)
    }

    fn secret(&self, slot: Slot) -> bool {
        match slot {
            Slot::Field(Field::Custom(n)) => self.secret_custom(n),
            Slot::Field(field) => is_secret(field),
            Slot::History(_) => true,
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct FieldShown {
    pub slot: Slot,
    /// A custom field's own name.
    pub name: Option<Text>,
    /// `None`: masked, or still being read.
    pub value: Option<Text>,
    /// Has `"Mostrar"`.
    pub secret: bool,
}

#[derive(Debug, PartialEq)]
pub struct DetailShown {
    pub id: String,
    pub kind: ItemKind,
    pub name: Text,
    pub folder: Option<Text>,
    pub favorite: bool,
    pub uris: Vec<Text>,
    pub fields: Vec<FieldShown>,
    /// The old passwords.
    pub history: Vec<FieldShown>,
    /// The last edit, RFC 3339; empty until read.
    pub edited: String,
    pub fillable: bool,
    /// The code may be filled: a login of the frame with a one-time code.
    pub code_fill: bool,
    pub refusal: Option<String>,
    pub confirm: Option<String>,
    /// SSH keys are read only.
    pub editable: bool,
    /// The seconds the code on show still counts.
    pub totp_left: Option<u64>,
}

impl Menu {
    pub(super) fn open(&mut self, id: &str) -> Vec<Out> {
        let id = id.to_owned();
        self.go(Place::Detail(Detail::new(id.clone())));
        vec![self.ask_rbw(ItemJob::Meta(id), Want::Meta)]
    }

    pub(super) fn have_meta(&mut self, meta: Meta) -> Vec<Out> {
        let kind = match &self.place {
            Place::Detail(d) => self.entry(&d.id).map(|e| e.kind),
            _ => None,
        };
        let Place::Detail(detail) = &mut self.place else {
            return Vec::new();
        };
        let Some(kind) = kind else {
            return Vec::new();
        };
        // The list has a login's user name already.
        let has = |f: &Field| meta.fields.iter().any(|n| *n == f.name());
        detail.queue = fields_of(kind)
            .iter()
            .copied()
            .filter(|f| (!is_secret(*f) || *f == Field::Totp) && has(f))
            .filter(|f| kind != ItemKind::Login || *f != Field::Username)
            .chain(
                (0u32..)
                    .zip(&meta.custom)
                    .filter(|(_, c)| !c.hidden)
                    .map(|(n, _)| Field::Custom(n)),
            )
            .collect();
        detail.queue.reverse();
        detail.meta = Some(meta);
        self.next_plain()
    }

    fn next_plain(&mut self) -> Vec<Out> {
        let Place::Detail(detail) = &mut self.place else {
            return Vec::new();
        };
        match detail.queue.pop() {
            Some(field) => {
                let job = ItemJob::Get(detail.id.clone(), field);
                let want = match field {
                    Field::Totp => Want::Code,
                    _ => Want::Plain(field),
                };
                if field == Field::Totp && self.sharing {
                    return self.next_plain();
                }
                vec![self.ask_rbw(job, want)]
            }
            None => Vec::new(),
        }
    }

    /// The one-time code read on opening: on show until its period ends.
    pub(super) fn have_code(&mut self, value: Text, now: Instant) -> Vec<Out> {
        let mut outs = self.show(Slot::Field(Field::Totp), value, now);
        outs.extend(self.next_plain());
        outs
    }

    pub(super) fn have_plain(&mut self, field: Field, value: Option<Text>) -> Vec<Out> {
        if let (Place::Detail(detail), Some(value)) = (&mut self.place, value) {
            detail.plain.push((field, value));
        }
        self.next_plain()
    }

    /// The job that reads `slot` of the item on show.
    fn read(&self, slot: Slot) -> Option<ItemJob> {
        let Place::Detail(detail) = &self.place else {
            return None;
        };
        detail.meta.as_ref()?;
        Some(match slot {
            Slot::Field(field) => ItemJob::Get(detail.id.clone(), field),
            Slot::History(n) => ItemJob::History(detail.id.clone(), n),
        })
    }

    pub(super) fn reveal(&mut self, slot: Slot) -> Vec<Out> {
        if self.sharing {
            self.notice = Some(self.texts.sharing);
            return Vec::new();
        }
        match self.read(slot) {
            Some(job) => vec![self.ask_rbw(job, Want::Show(slot))],
            None => Vec::new(),
        }
    }

    pub(super) fn show(&mut self, slot: Slot, value: Text, now: Instant) -> Vec<Out> {
        if self.sharing {
            self.notice = Some(self.texts.sharing);
            return Vec::new();
        }
        let Place::Detail(detail) = &mut self.place else {
            return Vec::new();
        };
        detail.hide(slot);
        // A one-time code goes when its period ends, not later.
        let lasts = match slot {
            Slot::Field(Field::Totp) => Duration::from_secs(totp_left(unix_now())),
            _ => REVEAL_FOR,
        };
        let at = now.checked_sub(REVEAL_FOR - lasts).unwrap_or(now);
        detail.revealed.push((slot, value, at));
        vec![Out::Wake(lasts)]
    }

    pub(super) fn copy_value(&mut self, slot: Slot) -> Vec<Out> {
        let Place::Detail(detail) = &self.place else {
            return Vec::new();
        };
        let id = detail.id.clone();
        if let Some(value) = detail.value(slot).cloned() {
            return self.copy(&value);
        }
        let login = self
            .entry(&id)
            .filter(|e| e.kind == ItemKind::Login)
            .cloned();
        match (slot, login) {
            (Slot::Field(Field::Username), Some(entry)) => {
                let user = Text::new(entry.user.as_deref().unwrap_or_default());
                self.copy(&user)
            }
            (Slot::Field(Field::Password), Some(_)) => vec![Out::Run(Job::Copy { item: id })],
            _ => match self.read(slot) {
                Some(job) => vec![self.ask_rbw(job, Want::Copy)],
                None => Vec::new(),
            },
        }
    }

    pub(super) fn copy_uri(&mut self, at: usize) -> Vec<Out> {
        let Place::Detail(detail) = &self.place else {
            return Vec::new();
        };
        let uri = self.entry(&detail.id).and_then(|e| e.uris.get(at));
        match uri.map(|u| Text::new(u)) {
            Some(uri) => self.copy(&uri),
            None => Vec::new(),
        }
    }

    pub(super) fn detail_shown(&self, detail: &Detail, now: Instant) -> DetailShown {
        let entry = self.entry(&detail.id);
        let kind = entry.map_or(ItemKind::Login, |e| e.kind);
        let meta = detail.meta.as_ref();
        let field = |slot: Slot, name: Option<Text>| {
            let secret = detail.secret(slot);
            let shown = detail
                .revealed
                .iter()
                .find(|(s, _, at)| *s == slot && fresh(*at, now))
                .map(|(_, v, _)| v.clone());
            let value = match slot {
                _ if secret => shown,
                Slot::Field(Field::Username) if kind == ItemKind::Login => {
                    entry.and_then(|e| e.user.as_deref()).map(Text::new)
                }
                _ => detail.value(slot).cloned(),
            };
            FieldShown {
                slot,
                name,
                value,
                secret,
            }
        };
        let has = |f: &Field| meta.is_some_and(|m| m.fields.iter().any(|n| *n == f.name()));
        let custom = (0u32..)
            .zip(meta.map(|m| m.custom.as_slice()).unwrap_or_default())
            .map(|(n, c)| field(Slot::Field(Field::Custom(n)), Some(Text::new(&c.name))));
        let fields = fields_of(kind)
            .iter()
            .filter(|f| has(f))
            .map(|f| field(Slot::Field(*f), None))
            .chain(custom)
            .collect();
        let code_on_show = detail
            .revealed
            .iter()
            .any(|(s, _, at)| *s == Slot::Field(Field::Totp) && fresh(*at, now));
        DetailShown {
            totp_left: code_on_show.then(|| totp_left(unix_now())),
            id: detail.id.clone(),
            kind,
            name: Text::new(entry.map_or("", |e| &e.name)),
            folder: entry.and_then(|e| e.folder.as_deref()).map(Text::new),
            favorite: entry.is_some_and(|e| e.favorite),
            uris: entry
                .map(|e| e.uris.iter().map(|u| Text::new(u)).collect())
                .unwrap_or_default(),
            fields,
            history: (0..meta.map_or(0, |m| m.history))
                .map(|n| field(Slot::History(n), None))
                .collect(),
            edited: meta.map(|m| m.edited.clone()).unwrap_or_default(),
            fillable: kind == ItemKind::Login && self.can_fill(),
            code_fill: self.can_fill()
                && self.suggested().iter().any(|e| e.id == detail.id)
                && detail
                    .meta
                    .as_ref()
                    .is_some_and(|m| m.fields.iter().any(|f| *f == Field::Totp.name())),
            refusal: self.refusal_line(),
            confirm: self.list_shown().confirm,
            editable: kind != ItemKind::SshKey && self.writable(),
        }
    }
}
