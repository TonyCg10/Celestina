//! The trash tab, and moving an item there (after the question) or back. Berilo never deletes for good.

use super::{list, Ask, ItemJob, Menu, Out, Place, RowShown, Text, Want};

#[derive(Debug, PartialEq)]
pub struct TrashShown {
    pub search: Text,
    pub rows: Vec<RowShown>,
}

impl Menu {
    pub(super) fn ask_trash(&mut self) {
        if let Place::Detail(detail) = &self.place {
            if let Some(entry) = self.entry(&detail.id) {
                self.ask = Some(Ask::Trash(Text::new(&entry.name)));
            }
        }
    }

    pub(super) fn trash_confirmed(&mut self) -> Vec<Out> {
        if !matches!(self.ask, Some(Ask::Trash(_))) {
            return Vec::new();
        }
        self.ask = None;
        if !self.may_write() {
            return Vec::new();
        }
        let Place::Detail(detail) = &self.place else {
            return Vec::new();
        };
        let job = ItemJob::Trash(detail.id.clone());
        vec![self.ask_rbw(job, Want::Move)]
    }

    pub(super) fn restore(&mut self, id: String) -> Vec<Out> {
        let trashed = self.entry(&id).is_some_and(|e| e.deleted.is_some());
        if !trashed || !self.may_write() {
            return Vec::new();
        }
        let job = ItemJob::Restore(id);
        if self.pending.iter().any(|(j, _)| *j == job) {
            return Vec::new();
        }
        vec![self.ask_rbw(job, Want::Move)]
    }

    pub(super) fn trash_shown(&self) -> TrashShown {
        TrashShown {
            search: Text::new(&self.trash_query),
            rows: self
                .items
                .iter()
                .filter(|e| e.deleted.is_some() && list::matches(e, &self.trash_query))
                .map(|e| list::row(e, false))
                .collect(),
        }
    }
}
