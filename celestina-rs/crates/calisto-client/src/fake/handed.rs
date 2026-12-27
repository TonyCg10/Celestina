//! Fake of the document portal: what the `obsidian` profile of the preview was handed, and the
//! `handed_withdraw` action over it.

use std::collections::BTreeMap;

use super::{done, refusal, FakeState};
use crate::client::CallError;
use crate::handed::{Handed, HandedItem, MAX_HANDED_IDS};
use crate::proto::{
    Action, ActionResult, Area, Effect, ErrorCode, Item, ProtocolError, Reason, ResultStatus,
};

/// The approved preview's documents, one `{"name", "items"}` object per line.
pub(super) fn load_documents(text: &str) -> BTreeMap<String, Vec<HandedItem>> {
    #[derive(serde::Deserialize)]
    struct Line {
        name: String,
        items: Vec<HandedItem>,
    }
    text.lines()
        .filter_map(|line| serde_json::from_str::<Line>(line).ok())
        .map(|line| (line.name, line.items))
        .collect()
}

fn silent() -> CallError {
    CallError::Service(ProtocolError {
        code: ErrorCode::Unavailable,
        message: "the document portal does not answer".to_owned(),
        supported_versions: Vec::new(),
        reason: None,
    })
}

impl FakeState {
    fn has_profile(&self, name: &str) -> bool {
        self.areas.get(&Area::Profiles).is_some_and(|store| {
            store
                .items
                .values()
                .any(|item| matches!(item, Item::Profile(p) if p.key == name))
        })
    }

    pub(super) fn handed(&self, name: &str) -> Result<Handed, CallError> {
        if !self.has_profile(name) && !self.handed.contains_key(name) {
            return Err(CallError::Invalid("no profile of that name"));
        }
        if self.portal_silent {
            return Err(silent());
        }
        let mut items = self.handed.get(name).cloned().unwrap_or_default();
        items.sort_by(|a, b| a.path.cmp(&b.path));
        let more = items.len().saturating_sub(MAX_HANDED_IDS);
        items.truncate(MAX_HANDED_IDS);
        Ok(Handed {
            items,
            more: u32::try_from(more).unwrap_or(u32::MAX),
        })
    }

    /// The real service journals a record that cannot be undone; the fake journals none.
    pub(super) fn withdraw(
        &mut self,
        actions: &[Action],
        dry_run: bool,
    ) -> Result<ActionResult, CallError> {
        let [Action::HandedWithdraw { name, ids }] = actions else {
            return Ok(refusal(Reason::InvalidTarget, dry_run));
        };
        if !self.has_profile(name) && !self.handed.contains_key(name) {
            return Ok(refusal(Reason::InvalidTarget, dry_run));
        }
        if self.portal_silent {
            return Err(silent());
        }
        let named = |item: &HandedItem| ids.as_ref().is_none_or(|ids| ids.contains(&item.id));
        let effects: Vec<Effect> = self
            .handed
            .get(name)
            .into_iter()
            .flatten()
            .filter(|item| named(item))
            .map(|item| Effect::Handed {
                profile: name.clone(),
                path: item.path.clone(),
                mode: item.mode.clone(),
            })
            .collect();
        let status = if effects.is_empty() {
            ResultStatus::Already
        } else {
            ResultStatus::Applied
        };
        if !dry_run && !effects.is_empty() {
            if let Some(result) = self.injected() {
                return Ok(result);
            }
            if let Some(items) = self.handed.get_mut(name) {
                items.retain(|item| !named(item));
            }
        }
        Ok(done(status, dry_run, None, Vec::new(), effects))
    }
}
