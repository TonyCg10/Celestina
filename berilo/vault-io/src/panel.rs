//! The vault panel's model (3A, threat model 7.5): what it lists for the
//! frame, the first-fill line and what a click asks of the vault. Item
//! names and users live here only while the panel is open.

use url::Url;
use zeroize::Zeroize;

use berilo_engine::ViewId;
use berilo_settings::VaultConfirm;

use super::{
    fill::{self, Refusal, Seen, Target},
    matching,
    rbw::Item,
    rules::FillRules,
};

/// The vault as the panel sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Not checked yet this run.
    Unknown,
    /// No suite `rbw`, another version, or not set up: the browser works on.
    Off(Off),
    Locked,
    /// An unlock runs; the window is dimmed (7.3).
    Unlocking,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    Missing,
    Version,
    NotSetUp,
    /// `config show` differs from what Berilo wrote (7.2).
    Config,
    /// The settings name another server than the account's: locked until the
    /// person disconnects it.
    Server,
}

/// The first-fill line (D2), or the stronger one for an item of another
/// site chosen through search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub item: String,
    pub name: String,
    pub host: String,
    /// The item's own site, when it differs from the frame's.
    pub other: Option<String>,
}

/// What a click on a row asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Fill { item: String, target: Target },
    Confirm(Confirm),
}

pub struct Panel {
    pub view: ViewId,
    /// The frame that reported the login form; `None`: nothing to fill.
    pub target: Option<Target>,
    pub refusal: Option<Refusal>,
    items: Vec<Item>,
    pub query: String,
    pub selected: usize,
    pub confirm: Option<Confirm>,
    pub offline: bool,
    pub busy: bool,
    /// A one-line notice (a copy string).
    pub notice: Option<&'static str>,
    /// A code read for the panel, shown until it closes.
    pub code: Option<String>,
    rules: FillRules,
}

impl Panel {
    pub fn new(view: ViewId, target: Option<Target>) -> Self {
        let refusal = target.as_ref().and_then(|t| fill::check(t).err());
        Self {
            view,
            target,
            refusal,
            items: Vec::new(),
            query: String::new(),
            selected: 0,
            confirm: None,
            offline: false,
            busy: false,
            notice: None,
            code: None,
            rules: FillRules::default(),
        }
    }

    /// The person's rules; a line shown under other ones is taken back.
    pub fn set_rules(&mut self, rules: FillRules) {
        if self.rules != rules {
            self.rules = rules;
            self.confirm = None;
        }
    }

    pub fn set_items(&mut self, items: Vec<Item>) {
        self.drop_items();
        self.items = items;
        self.selected = 0;
    }

    pub fn has_item(&self, id: &str) -> bool {
        self.items.iter().any(|i| i.id == id)
    }

    fn frame_url(&self) -> Option<Url> {
        self.target
            .as_ref()
            .and_then(|t| Url::parse(&t.frame_url).ok())
    }

    /// The host the panel names: the frame's.
    pub fn host(&self) -> Option<String> {
        self.frame_url()
            .and_then(|u| u.host_str().map(str::to_owned))
    }

    /// The rows: the search when there is one, else the frame's items.
    pub fn rows(&self) -> Vec<&Item> {
        if !self.query.trim().is_empty() {
            return matching::search(&self.items, &self.query);
        }
        match self.frame_url() {
            Some(url) if self.refusal.is_none() => {
                matching::for_frame_by(&self.items, &url, self.rules.matching)
            }
            _ => Vec::new(),
        }
    }

    /// Whether filling is possible at all from this panel.
    pub fn can_fill(&self) -> bool {
        self.target.is_some() && self.refusal.is_none()
    }

    /// A click on row `at`: a fill, or the confirmation line first.
    pub fn choose(&mut self, at: usize, seen: &Seen) -> Option<Pick> {
        let rows = self.rows();
        let item = (*rows.get(at)?).clone();
        let target = self.target.clone().filter(|_| self.refusal.is_none())?;
        let frame = Url::parse(&target.frame_url).ok()?;
        let host = frame.host_str()?.to_owned();
        let same_site = matching::key_by(&frame, self.rules.matching)
            .is_some_and(|k| matching::offered(&item, &k));
        let known = match self.rules.confirm {
            VaultConfirm::First => seen.contains(&item.id, &host),
            VaultConfirm::Always => false,
            VaultConfirm::Never => true,
        };
        if same_site && known {
            return Some(Pick::Fill {
                item: item.id,
                target,
            });
        }
        let other = (!same_site).then(|| {
            item.uris
                .iter()
                .find_map(|u| matching::item_url(u).and_then(|u| u.host_str().map(str::to_owned)))
                .unwrap_or_default()
        });
        let confirm = Confirm {
            item: item.id,
            name: item.name,
            host,
            other,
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

    fn drop_items(&mut self) {
        for item in &mut self.items {
            item.name.zeroize();
            item.user.zeroize();
            item.uris.iter_mut().for_each(Zeroize::zeroize);
        }
        self.items.clear();
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.drop_items();
        if let Some(code) = &mut self.code {
            code.zeroize();
        }
    }
}

#[cfg(test)]
mod tests {
    use berilo_settings::{Choice, VaultMatch};

    use super::*;

    const ID: &str = "0b5f7c4e-1a2b-4c3d-8e9f-001122334455";

    fn target(url: &str) -> Target {
        Target {
            frame_id: "f".into(),
            frame_url: url.into(),
            top_url: url.into(),
            commits: 1,
            cert_exception: false,
            devtools: false,
        }
    }

    fn bank() -> Item {
        Item {
            id: ID.into(),
            name: "Banco".into(),
            user: "toni".into(),
            uris: vec!["https://banco.example".into()],
        }
    }

    #[test]
    fn first_fill_needs_the_line_then_fills() {
        let mut p = Panel::new(ViewId(1), Some(target("https://banco.example/login")));
        p.set_items(vec![bank()]);
        let mut seen = Seen::default();
        assert!(matches!(
            p.choose(0, &seen),
            Some(Pick::Confirm(Confirm { other: None, .. }))
        ));
        assert!(matches!(p.confirmed(), Some(Pick::Fill { .. })));
        seen.record(ID, "banco.example", "2026-12-20");
        assert!(matches!(p.choose(0, &seen), Some(Pick::Fill { .. })));
    }

    #[test]
    fn search_hit_of_another_site_names_both() -> Result<(), Box<dyn std::error::Error>> {
        let mut p = Panel::new(ViewId(1), Some(target("https://otro.example/")));
        p.set_items(vec![bank()]);
        assert!(p.rows().is_empty());
        p.query = "banco".into();
        let mut seen = Seen::default();
        seen.record(ID, "otro.example", "2026-12-20");
        match p.choose(0, &seen) {
            Some(Pick::Confirm(c)) => assert_eq!(c.other.as_deref(), Some("banco.example")),
            other => return Err(format!("expected the strong line, got {other:?}").into()),
        }
        Ok(())
    }

    fn ruled(url: &str, confirm: VaultConfirm, matching: VaultMatch) -> Panel {
        let mut p = Panel::new(ViewId(1), Some(target(url)));
        p.set_rules(FillRules { confirm, matching });
        p.set_items(vec![bank()]);
        p
    }

    #[test]
    fn always_asks_at_every_fill_and_never_at_none_of_a_match() {
        let mut seen = Seen::default();
        let at = "https://banco.example/login";
        let mut never = ruled(at, VaultConfirm::Never, VaultMatch::Domain);
        assert!(matches!(never.choose(0, &seen), Some(Pick::Fill { .. })));
        assert_eq!(never.confirm, None);
        seen.record(ID, "banco.example", "2026-12-26");
        let mut always = ruled(at, VaultConfirm::Always, VaultMatch::Domain);
        assert!(matches!(
            always.choose(0, &seen),
            Some(Pick::Confirm(Confirm { other: None, .. }))
        ));
        assert!(matches!(always.confirmed(), Some(Pick::Fill { .. })));
        assert!(matches!(always.choose(0, &seen), Some(Pick::Confirm(_))));
    }

    #[test]
    fn an_item_of_another_site_asks_under_every_rule() {
        let mut seen = Seen::default();
        let mut asks = |url: &str, confirm, matching| {
            let mut p = ruled(url, confirm, matching);
            let host = p.host().unwrap_or_default();
            seen.record(ID, &host, "2026-12-26");
            assert!(p.rows().is_empty(), "{url}: not offered");
            p.query = "banco".into();
            let pick = p.choose(0, &seen);
            assert!(
                matches!(&pick, Some(Pick::Confirm(c)) if c.other.as_deref() == Some("banco.example")),
                "{url} {confirm:?} {matching:?}: {pick:?}"
            );
        };
        for &confirm in VaultConfirm::ALL {
            for &matching in VaultMatch::ALL {
                asks("https://otro.example/", confirm, matching);
            }
            // Another host of the same domain is another site to this rule.
            asks("https://www.banco.example/", confirm, VaultMatch::Host);
        }
    }

    /// Whatever the settings say (threat model 11, "Fixed").
    #[test]
    fn no_rule_fills_over_http_across_sites_or_past_a_certificate() {
        let good = target("https://banco.example/");
        let bad = [
            target("http://banco.example/"),
            Target {
                top_url: "https://otro.example/".into(),
                ..good.clone()
            },
            Target {
                cert_exception: true,
                ..good.clone()
            },
            Target {
                devtools: true,
                ..good
            },
        ];
        let mut seen = Seen::default();
        seen.record(ID, "banco.example", "2026-12-26");
        for target in bad {
            for &confirm in VaultConfirm::ALL {
                for &matching in VaultMatch::ALL {
                    let mut p = Panel::new(ViewId(1), Some(target.clone()));
                    p.set_rules(FillRules { confirm, matching });
                    p.set_items(vec![bank()]);
                    p.query = "banco".into();
                    assert_eq!(p.rows().len(), 1);
                    assert_eq!(p.choose(0, &seen), None, "{target:?}");
                    assert_eq!(p.confirmed(), None);
                }
            }
        }
    }

    #[test]
    fn locked_panel_shows_no_item() {
        // Items arrive only from a list after unlock; a fresh panel has none.
        let p = Panel::new(ViewId(1), Some(target("https://banco.example/")));
        assert!(p.rows().is_empty());
    }

    #[test]
    fn refused_frame_offers_nothing_to_fill() {
        let mut p = Panel::new(ViewId(1), Some(target("http://banco.example/")));
        p.set_items(vec![bank()]);
        assert!(!p.can_fill());
        assert!(p.rows().is_empty());
        p.query = "banco".into();
        assert_eq!(p.rows().len(), 1, "search still lists, for copy");
        assert_eq!(p.choose(0, &Seen::default()), None);
    }

    #[test]
    fn fill_requires_native_gesture() {
        // The only way to a Fill is `choose`/`confirmed`, which the window
        // calls from a click or Enter in the panel; a bridge message has no
        // path here (Bridge outcomes carry no fill).
        let mut p = Panel::new(ViewId(1), Some(target("https://banco.example/")));
        p.set_items(vec![bank()]);
        assert_eq!(p.confirmed(), None, "no line was shown");
    }
}
