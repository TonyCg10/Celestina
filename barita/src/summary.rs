//! Resumen: one row per area, each leading to its page (the preview's list).

use calisto_client::{Area, Exposure, NEEDS_NEWER};
use celestina_app::{UiEvent, View, ViewCx};
use celestina_paint::Role;
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key};

use crate::{
    app::Section,
    clock::{self, parse_iso},
    connections::Connections,
    copy,
    source::{self, Env},
    widgets::{
        card_height, column_width, hint, line, page_area, plate, row_key, Line, Scroller, Tone,
        BLOCK_GAP, TALL_ROW,
    },
};

const PREFIX: &str = "barita-summary";

/// The rows of the page, in the side list's order after Resumen.
const ROWS: [Section; 10] = [
    Section::Vulnerabilities,
    Section::Sensors,
    Section::Permissions,
    Section::Reviews,
    Section::Connections,
    Section::Blocks,
    Section::Antivirus,
    Section::Listeners,
    Section::Services,
    Section::Drift,
];

/// A row of the page: what it says and whether it asks to be looked at.
struct Row {
    section: Section,
    icon: &'static str,
    tone: Tone,
    title: &'static str,
    sub: String,
}

#[derive(Debug, Default)]
pub struct Summary {
    scroll: Scroller,
}

impl Summary {
    pub fn new() -> Summary {
        Summary::default()
    }

    fn page_key() -> Key {
        Key::named("barita-summary-page")
    }

    /// The row of `section` a click named, if it was one.
    pub fn target(ev: &UiEvent) -> Option<Section> {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => ROWS
                .into_iter()
                .find(|section| row_key(PREFIX, section.index() as u64) == *key),
            _ => None,
        }
    }

    pub fn event(&mut self, ev: &UiEvent) -> bool {
        self.scroll.event(ev)
    }

    pub fn tick(&mut self, cx: &mut celestina_app::TickCx<'_>) {
        self.scroll.tick(Self::page_key(), cx);
    }

    fn rows(env: &Env) -> Vec<Row> {
        let area = |area: Area| env.source.area(area);
        let overview_view = area(Area::Overview);
        let overview = source::overview(&overview_view);
        let now = env.now();
        let count = |value: Option<u32>| value.unwrap_or(0);
        let vulnerabilities = {
            let data = overview.map(|o| &o.vulnerabilities);
            match data.and_then(|d| Some((d.total?, d.fixable?, d.data_as_of.as_deref()))) {
                Some((total, fixable, as_of)) => Row {
                    section: Section::Vulnerabilities,
                    icon: "circle-alert",
                    tone: if fixable > 0 { Tone::Warn } else { Tone::Plain },
                    title: copy::section::VULNERABILITIES,
                    sub: join(
                        copy::summary::vulnerabilities(fixable, total),
                        as_of
                            .and_then(parse_iso)
                            .map(|at| copy::summary::data_of(&env.zone.day(at))),
                    ),
                },
                None => unread(
                    Section::Vulnerabilities,
                    "circle-alert",
                    copy::section::VULNERABILITIES,
                ),
            }
        };
        let sensors_view = area(Area::Sensors);
        let sensors = source::sensors(&sensors_view);
        let sensors_row = match sensors.first() {
            Some(first) => Row {
                section: Section::Sensors,
                icon: "camera",
                tone: Tone::Live,
                title: copy::section::SENSORS,
                sub: join(
                    copy::sensors::uses(&first.app.name, &first.kind),
                    parse_iso(&first.since).map(|at| copy::summary::since(&clock::ago(now, at))),
                ),
            },
            None => Row {
                section: Section::Sensors,
                icon: "camera",
                tone: Tone::Plain,
                title: copy::section::SENSORS,
                sub: copy::summary::SENSORS_IDLE.to_owned(),
            },
        };
        let permissions = match overview {
            Some(o) => Row {
                section: Section::Permissions,
                icon: "key",
                tone: Tone::Plain,
                title: copy::section::PERMISSIONS,
                sub: join(
                    copy::summary::broad(count(o.permissions.broad)),
                    Some(copy::summary::orphans(count(o.permissions.orphan))),
                ),
            },
            None => unread(Section::Permissions, "key", copy::section::PERMISSIONS),
        };
        let reviews_view = area(Area::Reviews);
        let reviews = source::reviews(&reviews_view);
        let pending = reviews
            .iter()
            .filter(|r| r.state != calisto_client::ReviewState::Approved)
            .count() as u32;
        let reviews_row = Row {
            section: Section::Reviews,
            icon: "package",
            tone: if pending > 0 { Tone::Warn } else { Tone::Plain },
            title: copy::section::REVIEWS,
            sub: copy::summary::packages(reviews.len() as u32, pending),
        };
        let connections_row = connections_row(env, overview);
        let listeners_view = area(Area::Listeners);
        let listeners = source::listeners(&listeners_view);
        let (any, lan, loopback) = overview.map_or((0, 0, 0), |o| {
            (
                count(o.listeners.any),
                count(o.listeners.lan),
                count(o.listeners.loopback),
            )
        });
        let mut ports: Vec<u16> = listeners
            .iter()
            .filter(|l| l.exposure == Exposure::Any)
            .map(|l| l.port)
            .collect();
        ports.sort_unstable();
        ports.dedup();
        let ports: Vec<String> = ports.iter().map(u16::to_string).collect();
        let listeners_row = Row {
            section: Section::Listeners,
            icon: "globe",
            tone: Tone::Plain,
            title: copy::section::LISTENERS,
            sub: join(
                copy::summary::open_to_network(any + lan),
                Some(copy::summary::ports_and_local(&ports.join(", "), loopback)),
            ),
        };
        let services_row = match overview {
            Some(o) => Row {
                section: Section::Services,
                icon: "power",
                tone: Tone::Plain,
                title: copy::section::SERVICES,
                sub: join(
                    copy::summary::services(
                        count(o.services.system_at_boot),
                        count(o.services.user_at_boot),
                    ),
                    Some(copy::summary::BOOT_NOTE.to_owned()),
                ),
            },
            None => unread(Section::Services, "power", copy::section::SERVICES),
        };
        let drift_view = area(Area::Drift);
        let mut drift = source::drift(&drift_view);
        drift.sort_by(|a, b| b.first_seen.cmp(&a.first_seen));
        let last_day = overview.map_or(drift.len() as u32, |o| count(o.drift.last_day));
        let drift_row = Row {
            section: Section::Drift,
            icon: "clock-arrow-up",
            tone: if last_day > 0 {
                Tone::Warn
            } else {
                Tone::Plain
            },
            title: copy::section::DRIFT,
            sub: join(
                copy::summary::drift(last_day),
                drift.first().map(|d| {
                    copy::summary::last_drift(
                        copy::drift::kind(&d.kind),
                        &copy::drift::subject(&d.kind, &d.subject),
                    )
                }),
            ),
        };
        let mut rows = vec![vulnerabilities, sensors_row, permissions, reviews_row];
        rows.extend(connections_row);
        rows.extend(blocks_row(env));
        rows.extend(crate::antivirus::summary_row(env, overview).map(|row| Row {
            section: Section::Antivirus,
            icon: "search",
            tone: if row.warn { Tone::Warn } else { Tone::Plain },
            title: copy::section::ANTIVIRUS,
            sub: join(row.first, row.second),
        }));
        rows.extend([listeners_row, services_row, drift_row]);
        rows
    }

    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        let (width, height) = page_area(cx.size);
        let column = column_width(width);
        let theme = cx.theme;
        let rows = Self::rows(env);
        let count = rows.len();
        let inner = column - 2.0 * celestina_tokens::generated::spacing::CARD_INSET;
        let lines: Vec<View> = rows
            .into_iter()
            .map(|row| {
                let id = row.section.index() as u64;
                let chevron = view::icon(
                    Key::indexed("barita-summary-chevron", id),
                    "chevron-right",
                    icon::SM,
                )
                .tint(Role::TextFaint);
                line(
                    PREFIX,
                    Line {
                        id,
                        icon: row.icon,
                        badge: None,
                        tone: row.tone,
                        title: row.title.to_owned(),
                        sub: Some(row.sub),
                        trailing: vec![chevron],
                        trail: icon::SM,
                        interactive: true,
                        selected: false,
                    },
                    inner,
                    theme,
                )
            })
            .collect();
        let note = hint(
            Key::named("barita-summary-hint"),
            "eye",
            copy::summary::HINT,
            column,
            theme,
        );
        let content_height = card_height(count, TALL_ROW)
            + BLOCK_GAP
            + crate::widgets::note_height(copy::summary::HINT, column, theme);
        let content = view::col(Key::named("barita-summary-content"))
            .width(column)
            .gap(BLOCK_GAP)
            .child(plate(Key::named("barita-summary-card"), lines, column, cx))
            .child(note);
        self.scroll
            .view(Self::page_key(), content, content_height, height)
    }
}

/// The Bloqueos row. A Calisto older than protocol 6 cannot block, so it has no row.
fn blocks_row(env: &Env) -> Option<Row> {
    if env.source.area(Area::NetRules).reason.as_deref() == Some(NEEDS_NEWER) {
        return None;
    }
    Some(Row {
        section: Section::Blocks,
        icon: "circle-stop",
        tone: Tone::Plain,
        title: copy::section::BLOCKS,
        sub: crate::blocks::page::status(env),
    })
}

/// The Conexiones row. A Calisto 0.3 (protocol 2) has no such area, so it has no row; a newer one whose
/// overview has no figures yet shows the row's loading form.
fn connections_row(env: &Env, overview: Option<&calisto_client::OverviewItem>) -> Option<Row> {
    if env.source.area(Area::Connections).reason.as_deref() == Some(NEEDS_NEWER) {
        return None;
    }
    let sub = match overview.and_then(|o| o.connections.as_ref()) {
        Some(c) if c.new > 0 => {
            copy::summary::new_destinations(c.new, Connections::sole_new_app(env).as_deref())
        }
        Some(c) => join(
            copy::summary::talked(c.apps, c.destinations),
            Some(
                if c.learning {
                    copy::summary::LEARNING
                } else {
                    copy::summary::NONE_NEW
                }
                .to_owned(),
            ),
        ),
        None => copy::summary::NOT_READ.to_owned(),
    };
    let new = overview
        .and_then(|o| o.connections.as_ref())
        .is_some_and(|c| c.new > 0);
    Some(Row {
        section: Section::Connections,
        icon: "wifi",
        tone: if new { Tone::Warn } else { Tone::Plain },
        title: copy::section::CONNECTIONS,
        sub,
    })
}

fn unread(section: Section, icon: &'static str, title: &'static str) -> Row {
    Row {
        section,
        icon,
        tone: Tone::Plain,
        title,
        sub: copy::summary::NOT_READ.to_owned(),
    }
}

fn join(first: String, second: Option<String>) -> String {
    match second {
        Some(second) if !second.is_empty() => format!("{first} · {second}"),
        _ => first,
    }
}
