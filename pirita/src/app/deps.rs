//! A bottle's dependencies: the winetricks verbs with Spanish titles, which
//! of them the bottle already has (also under the names Bottles recorded),
//! and the modal that picks what to install.

use celestina_app::controls::RowState;
use std::{collections::BTreeSet, path::PathBuf};

use celestina_app::{
    controls::{button, check_capsule_mark, tall_row, text_field, ButtonKind},
    modal::{sized, DialogSize},
    scroll_area, ScrollState, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, FieldId, Justify, Key, View};
use pirita_core::Bottle;

use super::ui;
use crate::copy;
use pirita_io::winetricks::Verb;

/// The verbs with a Spanish title, in the order the modal lists them first.
pub const FEATURED: [&str; 8] = [
    "vcrun2022",
    "dotnet48",
    "d3dx9",
    "d3dcompiler_47",
    "xact",
    "corefonts",
    "vcrun2010",
    "d3dx11_43",
];

/// Rows the modal builds at most; a search narrows the rest.
pub const MAX_SHOWN: usize = 200;

/// The verb a name Bottles recorded stands for; a name that is already a verb is its own.
pub fn verb_of_bottles_name(name: &str) -> &str {
    match name {
        "vcredist2005" => "vcrun2005",
        "vcredist2008" => "vcrun2008",
        "vcredist2010" => "vcrun2010",
        "vcredist2012" => "vcrun2012",
        "vcredist2013" => "vcrun2013",
        "vcredist2015" => "vcrun2015",
        "vcredist2019" => "vcrun2019",
        "vcredist2022" => "vcrun2022",
        "d3dx11" => "d3dx11_43",
        "arial32" => "corefonts",
        other => other,
    }
}

/// Whether `bottle` has `verb`, under its own name or a Bottles one mapped to it.
pub fn is_installed(bottle: &Bottle, verb: &str) -> bool {
    bottle
        .dependencies
        .iter()
        .any(|dependency| verb_of_bottles_name(&dependency.name) == verb)
}

/// A row of the modal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerbEntry {
    pub verb: String,
    pub title: String,
    pub detail: String,
    pub installed: bool,
}

fn matches(query: &str, verb: &str, title: &str, own_title: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || verb.to_lowercase().contains(&query)
        || title.to_lowercase().contains(&query)
        || own_title.to_lowercase().contains(&query)
}

/// The rows to show for `query`: the featured verbs first, then winetricks'
/// list by category. With no list yet only the featured verbs show.
pub fn entries(verbs: &[Verb], bottle: &Bottle, query: &str) -> Vec<VerbEntry> {
    let make = |verb: &str, own_title: &str| {
        let title = copy::verb_title(verb).map_or_else(|| own_title.to_owned(), str::to_owned);
        let installed = is_installed(bottle, verb);
        let detail = if installed {
            copy::installed_in(&bottle.name)
        } else {
            copy::verb_detail(verb).map_or_else(|| format!("{verb} · {own_title}"), str::to_owned)
        };
        (
            matches(query, verb, &title, own_title),
            VerbEntry {
                verb: verb.to_owned(),
                title,
                detail,
                installed,
            },
        )
    };
    let own_title_of = |verb: &str| {
        verbs
            .iter()
            .find(|v| v.name == verb)
            .map_or("", |v| v.title.as_str())
    };
    let mut out: Vec<VerbEntry> = FEATURED
        .iter()
        .filter(|verb| verbs.is_empty() || verbs.iter().any(|v| &v.name == *verb))
        .map(|verb| make(verb, own_title_of(verb)))
        .filter(|(shown, _)| *shown)
        .map(|(_, entry)| entry)
        .collect();
    let mut rest: Vec<&Verb> = verbs
        .iter()
        .filter(|v| !FEATURED.contains(&v.name.as_str()))
        .collect();
    rest.sort_by(|a, b| (&a.category, &a.name).cmp(&(&b.category, &b.name)));
    out.extend(
        rest.into_iter()
            .map(|v| make(&v.name, &v.title))
            .filter(|(shown, _)| *shown)
            .map(|(_, entry)| entry),
    );
    out.truncate(MAX_SHOWN);
    out
}

/// The modal while it is open.
#[derive(Debug)]
pub struct DepsModal {
    /// The folder of the bottle the dependencies go to.
    pub dir: PathBuf,
    /// winetricks' list, once read.
    pub verbs: Option<Vec<Verb>>,
    pub query: FieldId,
    pub query_text: String,
    pub selected: BTreeSet<String>,
    pub scroll: ScrollState,
}

/// The query field's id: one modal at a time.
pub const QUERY_FIELD: FieldId = FieldId(0x5049_5201);

impl DepsModal {
    pub fn new(dir: PathBuf) -> DepsModal {
        DepsModal {
            dir,
            verbs: None,
            query: QUERY_FIELD,
            query_text: String::new(),
            selected: BTreeSet::new(),
            scroll: ScrollState::new(),
        }
    }

    /// Selects or deselects `verb`.
    pub fn toggle(&mut self, verb: &str) {
        if !self.selected.remove(verb) {
            self.selected.insert(verb.to_owned());
        }
    }

    /// The selected verbs in a stable order, without any the bottle has.
    pub fn queue(&self, bottle: &Bottle) -> Vec<String> {
        self.selected
            .iter()
            .filter(|verb| !is_installed(bottle, verb))
            .cloned()
            .collect()
    }
}

pub fn verb_key(index: usize) -> Key {
    Key::indexed("pirita-deps-verb", index as u64)
}

pub fn query_key() -> Key {
    Key::named("pirita-deps-query")
}

pub fn list_key() -> Key {
    Key::named("pirita-deps-list")
}

pub fn cancel_key() -> Key {
    Key::named("pirita-deps-cancel")
}

pub fn install_key() -> Key {
    Key::named("pirita-deps-install")
}

/// Rows the list shows without scrolling.
const VISIBLE_ROWS: f32 = 7.0;

/// The list's viewport: [`VISIBLE_ROWS`], fewer in a window too low for them
/// and the rest of the card.
fn list_height(cx: &ViewCx<'_>) -> f32 {
    let metrics = &cx.theme.metrics;
    let row = ui::tall_row_height(cx);
    let around = metrics.field
        + metrics.button
        + 2.0 * cx.theme.type_scale.title * 1.4
        + 8.0 * cx.theme.spacing.lg;
    (VISIBLE_ROWS * row).min(cx.size.1 - around).max(row)
}

/// The dialog's body: title, search, list, footer and buttons.
pub fn modal(
    cx: &ViewCx<'_>,
    state: &DepsModal,
    bottle: &Bottle,
    runner: &str,
    winetricks: &str,
) -> View {
    let scale = &cx.theme.type_scale;
    let shown = entries(
        state.verbs.as_deref().unwrap_or(&[]),
        bottle,
        &state.query_text,
    );
    let rows: Vec<View> = shown
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let on = state.selected.contains(&entry.verb) || entry.installed;
            let mark = if entry.installed {
                view::icon(
                    Key::indexed("pirita-deps-installed", index as u64),
                    "check",
                    icon::MD,
                )
                .tint(Role::TextLo)
            } else {
                check_capsule_mark(
                    verb_key(index),
                    Key::indexed("pirita-deps-check", index as u64),
                    on,
                    true,
                    cx,
                )
            };
            tall_row(
                verb_key(index),
                vec![
                    ui::title_over_detail(
                        "pirita-deps",
                        index as u64,
                        &entry.title,
                        &entry.detail,
                        cx,
                    ),
                    mark,
                ],
                if entry.installed {
                    RowState::Static
                } else {
                    RowState::Control
                },
                cx,
            )
        })
        .collect();
    let list = scroll_area(
        list_key(),
        &state.scroll,
        list_height(cx),
        view::col(Key::named("pirita-deps-rows")).children(rows),
    );
    let loading = state.verbs.is_none();
    let count = state
        .selected
        .iter()
        .filter(|v| !is_installed(bottle, v))
        .count();
    let mut body = view::col(Key::named("pirita-deps-body"))
        .gap(cx.theme.spacing.md)
        .child(
            ui::text(
                Key::named("pirita-deps-title"),
                copy::INSTALL_DEPS,
                scale.title,
                Weight::Semibold,
                Role::TextHi,
            )
            .wrap(),
        )
        .child(text_field(
            query_key(),
            state.query,
            copy::DEPS_SEARCH,
            None,
            true,
            cx,
        ));
    if loading {
        body = body.child(ui::text(
            Key::named("pirita-deps-loading"),
            copy::LOADING_VERBS,
            scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
        ));
    }
    body = body
        .child(list)
        .child(ui::text(
            Key::named("pirita-deps-footer"),
            &copy::deps_footer(winetricks, runner),
            scale.row_secondary,
            Weight::Regular,
            Role::TextFaint,
        ))
        .child(
            view::row(Key::named("pirita-deps-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    cancel_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(
                    install_key(),
                    &copy::install_n(count),
                    ButtonKind::Main,
                    count > 0,
                    cx,
                )),
        );
    sized(DialogSize::Wide, body)
}
