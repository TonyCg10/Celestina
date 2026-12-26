//! The Historial page: pacman's last transactions and Flatpak's history, each row opening to
//! its packages and versions.

use std::{collections::HashSet, time::Duration};

use celestina_app::{AppCx, TickCx, UiEvent, View, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, Plate};
use malaquita_core::history::{
    parse_flatpak_history, read, Action, FlatpakChange, Kind, Transaction,
};
use taffy::AlignItems;

use crate::{
    copy, exec,
    section::{Load, SectionMessage, SectionView},
    source::Env,
    widgets::{blank, id_of, style, Scroller, Stack, ROW_HEIGHT, TALL_ROW},
};

const PACMAN_LOG: &str = "/var/log/pacman.log";
const LOG_TAIL: u64 = 8 * 1024 * 1024;
const LIMIT: usize = 500;
/// Package lines an opened row shows.
const OPEN_LINES: usize = 14;

/// What the two logs say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryRead {
    /// Oldest first, as the log is.
    pub transactions: Vec<Transaction>,
    pub flatpak: Vec<FlatpakChange>,
}

/// Reads the real machine; blocks.
pub fn read_system() -> HistoryRead {
    let log = exec::read_tail(std::path::Path::new(PACMAN_LOG), LOG_TAIL).unwrap_or_default();
    let flatpak = exec::which("flatpak")
        .and_then(|p| {
            exec::capture(
                &p,
                &[
                    "history",
                    "--columns=time,change,ref,branch,installation,remote",
                ],
                Duration::from_secs(20),
                1 << 20,
            )
            .ok()
        })
        .map(|got| parse_flatpak_history(&got.stdout, LIMIT))
        .unwrap_or_default();
    HistoryRead {
        transactions: read(&log, LIMIT),
        flatpak,
    }
}

/// A worker's answer.
#[derive(Debug)]
pub enum Msg {
    Read(HistoryRead),
}

/// One row of the list, either source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// What orders and identifies it.
    pub id: String,
    pub flatpak: bool,
    pub kind: Kind,
    pub when: String,
    pub summary: String,
    /// `(action word, name, versions)`.
    pub lines: Vec<(&'static str, String, String)>,
}

fn action_word(action: Action) -> &'static str {
    match action {
        Action::Installed => copy::history::INSTALLED,
        Action::Upgraded => copy::history::UPGRADED,
        Action::Downgraded => copy::history::DOWNGRADED,
        Action::Reinstalled => copy::history::REINSTALLED,
        Action::Removed => copy::history::REMOVED,
    }
}

/// The rows of `read`, newest first.
pub fn entries(read: &HistoryRead) -> Vec<Entry> {
    let mut out: Vec<Entry> = read
        .transactions
        .iter()
        .rev()
        .map(|t| {
            let mut counts = [0usize; 5];
            for c in &t.packages {
                counts[c.action as usize] += 1;
            }
            Entry {
                id: format!("p{}", t.started),
                flatpak: false,
                kind: t.kind,
                when: copy::history::when(t.started),
                summary: copy::history::summary(&counts),
                lines: t
                    .packages
                    .iter()
                    .map(|c| {
                        let versions = match (&c.from, &c.to) {
                            (Some(a), Some(b)) => format!("{a} → {b}"),
                            (None, Some(b)) => b.clone(),
                            (Some(a), None) => a.clone(),
                            (None, None) => String::new(),
                        };
                        (action_word(c.action), c.name.clone(), versions)
                    })
                    .collect(),
            }
        })
        .collect();
    out.extend(read.flatpak.iter().rev().enumerate().map(|(at, f)| Entry {
        id: format!("f{at}"),
        flatpak: true,
        kind: if f.change.contains("uninstall") {
            Kind::Remove
        } else {
            Kind::Install
        },
        when: f.time.clone(),
        summary: copy::history::flatpak_summary(&f.change),
        lines: vec![(
            copy::history::FLATPAK_LINE,
            f.id.clone(),
            format!("{} · {}", f.branch, f.remote),
        )],
    }));
    out
}

fn scroll_key() -> Key {
    Key::named("malaquita-history-scroll")
}
pub fn row_key(index: usize) -> Key {
    Key::indexed("malaquita-history-row", index as u64)
}

/// The page.
pub struct History {
    env: Env,
    load: Load<Vec<Entry>>,
    open: HashSet<String>,
    scroller: Scroller,
}

/// The page of this section.
pub fn page(env: &Env) -> Box<dyn SectionView> {
    Box::new(History::new(env.clone()))
}

impl History {
    pub fn new(env: Env) -> History {
        History {
            env,
            load: Load::Idle,
            open: HashSet::new(),
            scroller: Scroller::default(),
        }
    }

    fn start(&mut self) {
        self.load = Load::Loading;
        let source = std::sync::Arc::clone(&self.env.source);
        if let Err(error) = self.env.workers.spawn(
            move || Msg::Read(source.history()),
            |msg| crate::app::Message::Section(SectionMessage::History(msg)),
        ) {
            eprintln!("malaquita: no thread for the history: {error}");
        }
    }

    pub fn read(&mut self, read: &HistoryRead) {
        self.load = Load::Ready(entries(read));
    }

    pub fn entries(&self) -> &[Entry] {
        self.load.ready().map_or(&[], Vec::as_slice)
    }

    pub fn is_open(&self, index: usize) -> bool {
        self.entries()
            .get(index)
            .is_some_and(|e| self.open.contains(&e.id))
    }

    pub fn toggle(&mut self, index: usize) -> bool {
        let Some(id) = self.entries().get(index).map(|e| e.id.clone()) else {
            return false;
        };
        if !self.open.remove(&id) {
            self.open.insert(id);
        }
        true
    }
}

impl SectionView for History {
    fn view(&self, area: (f32, f32), cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let Some(entries) = self.load.ready() else {
            return blank(
                "malaquita-history-loading",
                "loader-circle",
                copy::history::LOADING_TITLE,
                copy::history::LOADING_TEXT,
                Vec::new(),
                area,
                theme,
            );
        };
        if entries.is_empty() {
            return blank(
                "malaquita-history-empty",
                "clock-arrow-up",
                copy::history::EMPTY_TITLE,
                copy::history::EMPTY_TEXT,
                Vec::new(),
                area,
                theme,
            );
        }
        let width = area.0;
        let inner = width - 2.0 * spacing::CARD_INSET;
        let mut rows = Vec::new();
        let mut height = 2.0 * spacing::CARD_INSET;
        for (index, entry) in entries.iter().enumerate() {
            let seed = id_of(&entry.id);
            let open = self.open.contains(&entry.id);
            let glyph = match (entry.flatpak, entry.kind) {
                (true, _) => "cloud",
                (_, Kind::Remove) => "user-trash",
                (_, Kind::Install) => "arrow-down",
                (_, Kind::Upgrade) => "view-refresh",
            };
            let mut head = view::row(row_key(index))
                .width(inner)
                .height(TALL_ROW)
                .radius(theme.radius_md)
                .gap(spacing::MD)
                .plate(Plate::Row)
                .interactive()
                .focusable()
                .label(copy::history::row_label(&entry.when, &entry.summary, open))
                .child(
                    view::icon(
                        Key::indexed("malaquita-history-icon", seed),
                        glyph,
                        celestina_tokens::generated::icon::MD,
                    )
                    .tint(Role::TextLo),
                )
                .child(
                    view::col(Key::indexed("malaquita-history-text", seed))
                        .child(view::text(
                            Key::indexed("malaquita-history-when", seed),
                            &entry.when,
                            style(
                                theme.type_scale.row_title,
                                Weight::Regular,
                                false,
                                Role::TextHi,
                            ),
                        ))
                        .child(view::text(
                            Key::indexed("malaquita-history-summary", seed),
                            &entry.summary,
                            style(
                                theme.type_scale.row_secondary,
                                Weight::Regular,
                                false,
                                Role::TextLo,
                            ),
                        )),
                );
            head.style.align_items = AlignItems::CENTER;
            head.style.padding.left = taffy::LengthPercentage::length(spacing::SM);
            rows.push(head);
            height += TALL_ROW;
            if open {
                for (at, (word, name, versions)) in entry.lines.iter().take(OPEN_LINES).enumerate()
                {
                    let lseed = id_of(&format!("{}{at}", entry.id));
                    let mut line = view::row(Key::indexed("malaquita-history-line", lseed))
                        .width(inner)
                        .height(ROW_HEIGHT * 0.7)
                        .gap(spacing::MD);
                    line.style.align_items = AlignItems::CENTER;
                    line.style.padding.left = taffy::LengthPercentage::length(spacing::XL);
                    let small = style(
                        theme.type_scale.row_secondary,
                        Weight::Regular,
                        false,
                        Role::TextLo,
                    );
                    line = line
                        .child(
                            view::text(Key::indexed("malaquita-history-word", lseed), word, small)
                                .width(96.0),
                        )
                        .child(view::text(
                            Key::indexed("malaquita-history-name", lseed),
                            name,
                            style(
                                theme.type_scale.row_secondary,
                                Weight::Regular,
                                false,
                                Role::TextHi,
                            ),
                        ))
                        .child(view::text(
                            Key::indexed("malaquita-history-versions", lseed),
                            versions,
                            style(
                                theme.type_scale.row_secondary,
                                Weight::Regular,
                                true,
                                Role::TextFaint,
                            ),
                        ));
                    rows.push(line);
                    height += ROW_HEIGHT * 0.7;
                }
                if entry.lines.len() > OPEN_LINES {
                    rows.push(
                        view::row(Key::indexed("malaquita-history-rest", seed))
                            .height(ROW_HEIGHT * 0.7)
                            .child(view::text(
                                Key::indexed("malaquita-history-rest-text", seed),
                                &copy::card::and_more(entry.lines.len() - OPEN_LINES),
                                style(
                                    theme.type_scale.row_secondary,
                                    Weight::Regular,
                                    false,
                                    Role::TextFaint,
                                ),
                            )),
                    );
                    height += ROW_HEIGHT * 0.7;
                }
            }
        }
        let mut stack = Stack::new(Key::named("malaquita-history-col"), width);
        stack.push(
            celestina_app::controls::card(Key::named("malaquita-history-card"), rows, cx)
                .width(width),
            height,
        );
        let (content, total) = stack.finish();
        self.scroller.view(scroll_key(), content, total, area.1)
    }

    fn event(&mut self, ev: &UiEvent, _cx: &mut AppCx<'_>) -> bool {
        match ev {
            UiEvent::Scroll(..) => self.scroller.event(ev),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let key = *key;
                (0..self.entries().len())
                    .find(|at| row_key(*at) == key)
                    .is_some_and(|at| self.toggle(at))
            }
            _ => false,
        }
    }

    fn message(&mut self, msg: SectionMessage, _cx: &mut AppCx<'_>) {
        if let SectionMessage::History(Msg::Read(read)) = msg {
            self.read(&read);
        }
    }

    fn shown(&mut self) {
        if matches!(self.load, Load::Idle) {
            self.start();
        }
    }

    fn invalidate(&mut self) {
        if !matches!(self.load, Load::Loading) {
            self.load = Load::Idle;
        }
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroller.tick(scroll_key(), cx);
    }
}
