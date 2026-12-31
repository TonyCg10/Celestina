//! The menu's list: suggestions, favourites and every item under the search and filters; and what a fill asks first (7.5).

use url::Url;
use zeroize::Zeroize;

use berilo_settings::VaultConfirm;

use super::{
    super::{
        fill::{Seen, Target},
        matching,
    },
    icons, Entry, Field, ItemJob, ItemKind, Job, Menu, Out, Text, Want,
};
use crate::rules::FillRules;

/// The first-fill line (D2), or the stronger one for an item of another
/// site chosen through search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub item: String,
    pub name: String,
    pub host: String,
    /// The item's own site, when it differs from the frame's.
    pub other: Option<String>,
    /// The line is for the one-time code, not the password.
    pub code: bool,
}

/// What asking to fill an item gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Fill { item: String, target: Target },
    Confirm(Confirm),
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowShown {
    pub id: String,
    pub kind: ItemKind,
    pub name: Text,
    pub user: Option<Text>,
    /// `"Rellenar"` may be offered: a suggestion of the frame.
    pub fillable: bool,
    /// When it went to the trash.
    pub deleted: Option<String>,
    /// The host whose icon the row may show.
    pub icon: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct ListShown {
    pub search: Text,
    pub kind: Option<ItemKind>,
    pub folder: Option<Option<String>>,
    pub folders: Vec<String>,
    /// The frame's logins, under `"Sugerencias para <site>"`.
    pub suggestions: Vec<RowShown>,
    pub favorites: Vec<RowShown>,
    pub all: Vec<RowShown>,
    /// Why nothing is filled here.
    pub refusal: Option<String>,
    /// The line a click on [`super::MenuClick::Confirm`] accepts.
    pub confirm: Option<String>,
}

pub(super) fn row(entry: &Entry, fillable: bool) -> RowShown {
    RowShown {
        id: entry.id.clone(),
        kind: entry.kind,
        name: Text::new(&entry.name),
        user: entry.user.as_deref().map(Text::new),
        fillable,
        deleted: entry.deleted.clone(),
        icon: entry.uris.iter().find_map(|uri| icons::eligible(uri)),
    }
}

/// Name, user or address, case ignored; an empty query matches all.
pub(super) fn matches(entry: &Entry, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    let has = |s: &str| s.to_lowercase().contains(&q);
    q.is_empty()
        || has(&entry.name)
        || entry.user.as_deref().is_some_and(has)
        || entry.uris.iter().any(|u| has(u))
}

impl Menu {
    /// The person's rules; a line shown under other ones is taken back.
    pub fn set_rules(&mut self, rules: FillRules) {
        if self.rules != rules {
            self.rules = rules;
            self.confirm = None;
        }
    }

    pub(crate) fn set_items(&mut self, mut items: Vec<Entry>) {
        self.drop_items();
        items.sort_by_cached_key(|e| e.name.to_lowercase());
        self.items = items;
    }

    pub(super) fn drop_items(&mut self) {
        for item in &mut self.items {
            item.name.zeroize();
            item.user.zeroize();
            item.folder.zeroize();
            item.uris.iter_mut().for_each(Zeroize::zeroize);
        }
        self.items.clear();
    }

    pub(crate) fn entry(&self, id: &str) -> Option<&Entry> {
        self.items.iter().find(|e| e.id == id)
    }

    fn frame_url(&self) -> Option<Url> {
        self.target
            .as_ref()
            .and_then(|t| Url::parse(&t.frame_url).ok())
    }

    /// The host the menu names: the frame's.
    pub fn host(&self) -> Option<String> {
        self.frame_url()
            .and_then(|u| u.host_str().map(str::to_owned))
    }

    /// Whether filling is possible at all from this menu.
    pub fn can_fill(&self) -> bool {
        self.target.is_some() && self.refusal.is_none()
    }

    /// The frame's logins.
    pub(crate) fn suggested(&self) -> Vec<&Entry> {
        let Some(frame) = self
            .frame_url()
            .filter(|_| self.refusal.is_none())
            .and_then(|u| matching::key_by(&u, self.rules.matching))
        else {
            return Vec::new();
        };
        self.items
            .iter()
            .filter(|e| e.kind == ItemKind::Login && e.deleted.is_none())
            .filter(|e| matching::offered(&e.uris, &frame))
            .collect()
    }

    fn filtered(&self, entry: &Entry) -> bool {
        entry.deleted.is_none()
            && self.kind.is_none_or(|k| k == entry.kind)
            && self
                .folder
                .as_ref()
                .is_none_or(|f| f.as_deref() == entry.folder.as_deref())
            && matches(entry, &self.query)
    }

    pub(super) fn list_shown(&self) -> ListShown {
        let suggested = self.suggested();
        let fill = |e: &Entry| row(e, suggested.iter().any(|s| s.id == e.id));
        let rows = |keep: &dyn Fn(&Entry) -> bool| {
            self.items
                .iter()
                .filter(|e| self.filtered(e) && keep(e))
                .map(fill)
                .collect()
        };
        let t = self.texts;
        ListShown {
            search: Text::new(&self.query),
            kind: self.kind,
            folder: self.folder.clone(),
            folders: self.folders.clone(),
            suggestions: rows(&|e| suggested.iter().any(|s| s.id == e.id)),
            favorites: rows(&|e| e.favorite),
            all: rows(&|_| true),
            refusal: self.refusal_line(),
            confirm: self.confirm.as_ref().map(|c| match &c.other {
                Some(site) => (t.other_site)(&c.name, site, &c.host),
                None if c.code => (t.first_code)(&c.name, &c.host),
                None => (t.first_fill)(&c.name, &c.host),
            }),
        }
    }

    pub(crate) fn refusal_line(&self) -> Option<String> {
        use crate::fill::Refusal;
        let t = self.texts;
        match (&self.target, &self.refusal) {
            (None, _) => Some(t.no_form.to_owned()),
            (_, Some(Refusal::NotSecure)) => Some(t.not_secure.to_owned()),
            (_, Some(Refusal::CrossSite { frame, top })) => Some((t.cross_site)(frame, top)),
            (_, Some(Refusal::CertException)) => Some(t.exception.to_owned()),
            (_, Some(Refusal::DevTools | Refusal::Changed)) => Some(t.changed.to_owned()),
            (Some(_), None) => None,
        }
    }

    /// A click to fill the login `id`: a fill, or the confirmation line first.
    pub fn choose(&mut self, id: &str, seen: &Seen) -> Option<Pick> {
        let entry = self
            .entry(id)
            .filter(|e| e.kind == ItemKind::Login && e.deleted.is_none())?;
        let target = self.target.clone().filter(|_| self.refusal.is_none())?;
        let frame = Url::parse(&target.frame_url).ok()?;
        let host = frame.host_str()?.to_owned();
        let same_site = matching::key_by(&frame, self.rules.matching)
            .is_some_and(|k| matching::offered(&entry.uris, &k));
        let known = match self.rules.confirm {
            VaultConfirm::First => seen.contains(&entry.id, &host),
            VaultConfirm::Always => false,
            VaultConfirm::Never => true,
        };
        if same_site && known {
            return Some(Pick::Fill {
                item: entry.id.clone(),
                target,
            });
        }
        let other = (!same_site).then(|| {
            entry
                .uris
                .iter()
                .find_map(|u| matching::item_url(u).and_then(|u| u.host_str().map(str::to_owned)))
                .unwrap_or_default()
        });
        let confirm = Confirm {
            item: entry.id.clone(),
            name: entry.name.clone(),
            host,
            other,
            code: false,
        };
        self.confirm = Some(confirm.clone());
        Some(Pick::Confirm(confirm))
    }

    /// The confirmation line was clicked: the fill it stood for.
    pub fn confirmed(&mut self) -> Option<Pick> {
        let confirm = self.confirm.take()?;
        let target = self.target.clone().filter(|_| self.refusal.is_none())?;
        Some(Pick::Fill {
            item: confirm.item,
            target,
        })
    }

    /// The line just asked for stands for the one-time code.
    pub(crate) fn confirm_code(&mut self, code: bool) {
        if let Some(confirm) = &mut self.confirm {
            confirm.code = code;
        }
    }

    pub(crate) fn confirm(&self) -> Option<&Confirm> {
        self.confirm.as_ref()
    }

    /// The row's copy: a login's password, else its type's main value.
    pub(super) fn copy_row(&mut self, id: &str) -> Vec<Out> {
        let Some((kind, id)) = self.entry(id).map(|e| (e.kind, e.id.clone())) else {
            return Vec::new();
        };
        let field = match kind {
            ItemKind::Login => return vec![Out::Run(Job::Copy { item: id })],
            ItemKind::Note => Field::Notes,
            ItemKind::Card => Field::Number,
            ItemKind::Identity => Field::Email,
            ItemKind::SshKey => Field::PublicKey,
        };
        vec![self.ask_rbw(ItemJob::Get(id, field), Want::RowCopy)]
    }
}
