//! Puertos: what listens, by reach (any network, the local one, this machine only).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use calisto_client::{Area, Attribution, Exposure, ListenerItem};
use celestina_app::{TickCx, UiEvent, View, ViewCx};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::{view, Key};

use crate::{
    copy,
    source::{self, Env},
    widgets::{
        card_height, column_width, hint, id_of, label, line, note_height, page_area, plate,
        row_key, Line, Scroller, Tone, BLOCK_GAP, LABEL_HEIGHT, TALL_ROW,
    },
};

const PREFIX: &str = "barita-listeners";
const EXPOSURES: [Exposure; 3] = [Exposure::Any, Exposure::Lan, Exposure::Loopback];

/// One row: the ports one application keeps open (or, for the network, one port).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: u64,
    pub name: Option<String>,
    pub ports: BTreeSet<u16>,
    pub protos: BTreeSet<String>,
    pub addresses: BTreeSet<String>,
    pub pid: Option<u32>,
    /// Calisto saw every process, so a listener without an application belongs to the system.
    pub full: bool,
}

/// The groups of every exposure: a network port is one row per port and application; this machine's
/// own are one row per application.
pub fn groups(items: &[&ListenerItem]) -> Vec<(Exposure, Vec<Group>)> {
    EXPOSURES
        .iter()
        .map(|exposure| {
            let mut by: BTreeMap<String, Group> = BTreeMap::new();
            for item in items.iter().filter(|item| &item.exposure == exposure) {
                let name = item
                    .app
                    .as_ref()
                    .map(|app| {
                        if app.name.is_empty() {
                            app.id.clone()
                        } else {
                            app.name.clone()
                        }
                    })
                    .filter(|name| !name.is_empty());
                let key = match (&name, *exposure == Exposure::Loopback) {
                    (Some(name), true) => name.clone(),
                    (None, true) => format!("~:{}", item.port),
                    (name, false) => format!("{}:{}", item.port, name.as_deref().unwrap_or("~")),
                };
                let group = by.entry(key.clone()).or_insert_with(|| Group {
                    id: id_of(&format!("{exposure:?}{key}")),
                    name,
                    ports: BTreeSet::new(),
                    protos: BTreeSet::new(),
                    addresses: BTreeSet::new(),
                    pid: item.pid,
                    full: item.attribution == Attribution::Full,
                });
                group.ports.insert(item.port);
                group.protos.insert(item.proto.as_str().to_uppercase());
                group.addresses.insert(item.address.clone());
            }
            let mut rows: Vec<Group> = by.into_values().collect();
            rows.sort_by_key(|group| group.ports.first().copied().unwrap_or(0));
            (exposure.clone(), rows)
        })
        .collect()
}

#[derive(Debug, Default)]
pub struct Listeners {
    open: HashSet<u64>,
    scroll: Scroller,
}

impl Listeners {
    pub fn new() -> Listeners {
        Listeners::default()
    }

    fn page_key() -> Key {
        Key::named("barita-listeners-page")
    }

    /// How many ports open to a network and how many stay on this machine, as Calisto counts them.
    pub fn counts(env: &Env) -> (u32, u32) {
        let overview = env.source.area(Area::Overview);
        if let Some(o) = source::overview(&overview) {
            let count = |value: Option<u32>| value.unwrap_or(0);
            return (
                count(o.listeners.any) + count(o.listeners.lan),
                count(o.listeners.loopback),
            );
        }
        let area = env.source.area(Area::Listeners);
        let items = source::listeners(&area);
        let (mut network, mut local) = (0, 0);
        for (exposure, rows) in groups(&items) {
            if exposure == Exposure::Loopback {
                local += rows.len() as u32;
            } else {
                network += rows.len() as u32;
            }
        }
        (network, local)
    }

    pub fn status(env: &Env) -> Option<String> {
        let (network, local) = Self::counts(env);
        Some(copy::status::listeners(network, local))
    }

    pub fn event(&mut self, ev: &UiEvent, env: &Env) -> bool {
        if let UiEvent::Click(key) | UiEvent::Activate(key) = ev {
            let area = env.source.area(Area::Listeners);
            let items = source::listeners(&area);
            for (_, rows) in groups(&items) {
                for group in rows.iter().filter(|group| group.ports.len() > 1) {
                    if row_key(PREFIX, group.id) == *key {
                        if !self.open.remove(&group.id) {
                            self.open.insert(group.id);
                        }
                        return true;
                    }
                }
            }
            return false;
        }
        self.scroll.event(ev)
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.tick(Self::page_key(), cx);
    }

    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(cx.size);
        let column = column_width(width);
        let inner = column - 2.0 * spacing::CARD_INSET;
        let area = env.source.area(Area::Listeners);
        let items = source::listeners(&area);
        let mut content = view::col(Key::named("barita-listeners-content"))
            .width(column)
            .gap(BLOCK_GAP);
        let mut total = 0.0;
        for (index, (exposure, rows)) in groups(&items).into_iter().enumerate() {
            if rows.is_empty() {
                continue;
            }
            let lines: Vec<View> = rows
                .iter()
                .map(|group| self.row(group, inner, theme))
                .collect();
            total += LABEL_HEIGHT + card_height(rows.len(), TALL_ROW) + 2.0 * BLOCK_GAP;
            content = content
                .child(label(
                    Key::indexed("barita-listeners-label", index as u64),
                    copy::listeners::heading(&exposure),
                    cx,
                ))
                .child(plate(
                    Key::indexed("barita-listeners-card", index as u64),
                    lines,
                    column,
                    cx,
                ));
        }
        if items.is_empty() {
            total += card_height(1, spacing::ROW_HEIGHT) + BLOCK_GAP;
            let none = line(
                PREFIX,
                Line {
                    id: u64::MAX,
                    icon: "globe",
                    badge: None,
                    tone: Tone::Plain,
                    title: copy::listeners::EMPTY.to_owned(),
                    sub: None,
                    trailing: Vec::new(),
                    trail: 0.0,
                    interactive: false,
                    selected: false,
                },
                inner,
                theme,
            );
            content = content.child(plate(
                Key::named("barita-listeners-empty"),
                vec![none],
                column,
                cx,
            ));
        }
        let note = if !items.is_empty() && items.iter().all(|i| i.attribution == Attribution::Full)
        {
            copy::listeners::HINT_FULL
        } else {
            copy::listeners::HINT
        };
        total += note_height(note, column, theme);
        content = content.child(hint(
            Key::named("barita-listeners-hint"),
            "info",
            note,
            column,
            theme,
        ));
        self.scroll.view(Self::page_key(), content, total, height)
    }

    fn row(&self, group: &Group, inner: f32, theme: &celestina_paint::Theme) -> View {
        let many = group.ports.len() > 1;
        let open = self.open.contains(&group.id);
        let protos = group.protos.iter().cloned().collect::<Vec<_>>().join(" y ");
        let sub = if many {
            let ports: Vec<String> = group.ports.iter().map(u16::to_string).collect();
            copy::listeners::many(&ports, open, &protos)
        } else {
            let addresses = group
                .addresses
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(" y ");
            format!("{protos} · {addresses}")
        };
        let badge = if many {
            group.ports.len().to_string()
        } else {
            group.ports.first().copied().unwrap_or(0).to_string()
        };
        let mut trailing = Vec::new();
        let mut trail = 0.0;
        if many {
            trailing.push(
                view::icon(
                    Key::indexed("barita-listeners-chevron", group.id),
                    if open { "chevron-up" } else { "chevron-down" },
                    icon::SM,
                )
                .tint(celestina_paint::Role::TextFaint),
            );
            trail += icon::SM;
        } else if let Some(pid) = group.pid {
            let text = copy::listeners::process(pid);
            trail += text.chars().count() as f32 * theme.type_scale.caption * 0.58;
            trailing.push(view::text(
                Key::indexed("barita-listeners-pid", group.id),
                &text,
                crate::widgets::style(
                    theme.type_scale.caption,
                    celestina_paint::Weight::Regular,
                    true,
                    celestina_paint::Role::TextFaint,
                ),
            ));
        }
        line(
            PREFIX,
            Line {
                id: group.id,
                icon: "globe",
                badge: Some(badge),
                tone: if group.name.is_none() && group.full {
                    Tone::Muted
                } else {
                    Tone::Plain
                },
                title: group.name.clone().unwrap_or_else(|| {
                    if group.full {
                        copy::listeners::SYSTEM
                    } else {
                        copy::listeners::UNIDENTIFIED
                    }
                    .to_owned()
                }),
                sub: Some(sub),
                trailing,
                trail,
                interactive: many,
                selected: false,
            },
            inner,
            theme,
        )
    }
}
