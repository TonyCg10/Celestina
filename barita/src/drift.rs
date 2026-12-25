//! Cambios: what Calisto saw appear in the last 30 days, with «Marcar como visto» (one `DriftAck`
//! per row, or all of them in one `act`) and «Deshacer» on the notice.

use std::sync::Arc;

use calisto_client::{
    Action, ActionKind, ActionResult, Area, CallError, DriftItem, ResultStatus, Source,
};
use celestina_app::{
    controls::{button_with_icon, icon_button, ButtonKind, Label},
    TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, spacing};
use celestina_ui::{view, Key};
use taffy::{AlignItems, LengthPercentageAuto};

use crate::{
    app::Section,
    clock::{self, parse_iso},
    copy,
    source::{self, Acted, Env},
    widgets::{
        blank, card_height, column_width, hint, id_of, line, note_height, page_area, plate, style,
        Line, Scroller, Tone, BLOCK_GAP, TALL_ROW,
    },
};

const PREFIX: &str = "barita-drift";
/// `UiEvent::NoticeAction` id of «Deshacer».
pub const UNDO: u32 = 1;
const TAG_ACK: u64 = 1;
const TAG_UNDO: u64 = 2;

/// What the person asked of Calisto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// Mark these changes as seen: one `act`, so one undo.
    Ack(Vec<String>),
    /// Undo the result with this id.
    Undo(String),
}

/// A call on its way to a worker.
pub struct Job {
    source: Arc<dyn Source>,
    call: Call,
}

impl Job {
    /// Asks Calisto. Blocks until it answers: a worker's.
    pub fn run(self) -> Acted {
        let (tag, result) = match &self.call {
            Call::Ack(keys) => {
                let actions: Vec<Action> = keys
                    .iter()
                    .map(|key| Action::DriftAck { key: key.clone() })
                    .collect();
                (TAG_ACK, self.source.act(&actions, false))
            }
            Call::Undo(id) => (TAG_UNDO, self.source.undo(id)),
        };
        Acted {
            section: Section::Drift,
            tag,
            result,
        }
    }
}

/// What the window tells the person after a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Feedback {
    /// It worked; `undoable` says the notice carries «Deshacer».
    Said { text: String, undoable: bool },
    /// It did not; the text says why.
    Failed(String),
}

#[derive(Debug, Default)]
pub struct Drift {
    scroll: Scroller,
    /// The text of the notice for the ack in flight.
    asked: Option<String>,
    /// The result a «Deshacer» would undo.
    undo_id: Option<String>,
    /// A call waits for its answer: a second click waits for it.
    busy: bool,
}

fn items_of(env: &Env) -> Vec<DriftItem> {
    let area = env.source.area(Area::Drift);
    let mut items: Vec<DriftItem> = source::drift(&area).into_iter().cloned().collect();
    items.sort_by(|a, b| b.first_seen.cmp(&a.first_seen).then(a.key.cmp(&b.key)));
    items
}

impl Drift {
    pub fn new() -> Drift {
        Drift::default()
    }

    fn page_key() -> Key {
        Key::named("barita-drift-page")
    }

    pub fn mark_all_key() -> Key {
        Key::named("barita-drift-mark-all")
    }

    pub fn mark_key(item: &DriftItem) -> Key {
        Key::indexed("barita-drift-mark", id_of(&item.key))
    }

    /// The keys of the changes shown now, newest first.
    pub fn shown(env: &Env) -> Vec<String> {
        items_of(env).into_iter().map(|item| item.key).collect()
    }

    pub fn status(env: &Env) -> Option<String> {
        let area = env.source.area(Area::Overview);
        let last_day = source::overview(&area).and_then(|o| o.drift.last_day);
        let count = last_day.unwrap_or_else(|| items_of(env).len() as u32);
        Some(copy::status::drift(if items_of(env).is_empty() {
            0
        } else {
            count
        }))
    }

    /// How many changes wait to be seen.
    pub fn count(env: &Env) -> u32 {
        items_of(env).len() as u32
    }

    fn can_ack(env: &Env) -> bool {
        env.source.actions().contains(&ActionKind::DriftAck)
    }

    /// What a click asks for, when it is one of this page's buttons.
    pub fn call_for(&self, key: Key, env: &Env) -> Option<Call> {
        if self.busy || !Self::can_ack(env) {
            return None;
        }
        let items = items_of(env);
        if key == Self::mark_all_key() && !items.is_empty() {
            let keys: Vec<String> = items
                .iter()
                .take(calisto_client::MAX_ACTIONS)
                .map(|item| item.key.clone())
                .collect();
            return Some(Call::Ack(keys));
        }
        items
            .iter()
            .find(|item| Self::mark_key(item) == key)
            .map(|item| Call::Ack(vec![item.key.clone()]))
    }

    /// The call «Deshacer» makes, if there is something to undo.
    pub fn undo_call(&mut self) -> Option<Call> {
        if self.busy {
            return None;
        }
        self.undo_id.take().map(Call::Undo)
    }

    /// Starts `call`: what the notice will say when it works is kept for the answer.
    pub fn job(&mut self, call: Call, env: &Env) -> Job {
        self.busy = true;
        if let Call::Ack(keys) = &call {
            self.asked = Some(match keys.len() {
                1 => copy::drift::MARKED_ONE.to_owned(),
                n => copy::drift::marked_many(n as u32),
            });
        }
        Job {
            source: Arc::clone(&env.source),
            call,
        }
    }

    /// The answer of a worker: what to tell the person.
    pub fn acted(&mut self, acted: Acted) -> Feedback {
        self.busy = false;
        let undo = acted.tag == TAG_UNDO;
        match acted.result {
            Ok(result) => self.worked(&result, undo),
            Err(error) => Feedback::Failed(calisto_client::copy::call_error(&error)),
        }
    }

    fn worked(&mut self, result: &ActionResult, undo: bool) -> Feedback {
        match result.status {
            ResultStatus::Applied | ResultStatus::Already => {
                if undo {
                    return Feedback::Said {
                        text: copy::drift::UNDONE.to_owned(),
                        undoable: false,
                    };
                }
                if result.undo_id.is_some() {
                    self.undo_id.clone_from(&result.undo_id);
                }
                Feedback::Said {
                    text: self
                        .asked
                        .take()
                        .unwrap_or_else(|| copy::drift::MARKED_ONE.to_owned()),
                    undoable: result.undo_id.is_some(),
                }
            }
            _ => Feedback::Failed(
                calisto_client::copy::reason(&result.status, result.reason.as_ref()).to_owned(),
            ),
        }
    }

    /// A call could not reach a worker.
    pub fn failed(&mut self, error: &CallError) -> Feedback {
        self.busy = false;
        Feedback::Failed(calisto_client::copy::call_error(error))
    }

    pub fn event(&mut self, ev: &UiEvent) -> bool {
        self.scroll.event(ev)
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.tick(Self::page_key(), cx);
    }

    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(cx.size);
        let items = items_of(env);
        if items.is_empty() {
            return blank(
                "barita-drift-empty",
                "check",
                copy::drift::EMPTY_TITLE,
                copy::drift::EMPTY_TEXT,
                Vec::new(),
                (width, height),
                theme,
            );
        }
        let column = column_width(width);
        let inner = column - 2.0 * spacing::CARD_INSET;
        let now = env.now();
        let can = Self::can_ack(env);
        let part = |n: u64| Key::indexed("barita-drift-bar", n);
        let heading = view::text(
            part(1),
            &copy::drift::heading(items.len() as u32),
            style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextFaint,
            ),
        );
        let mut spacer = view::row(part(2)).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        let mark_all = button_with_icon(
            Self::mark_all_key(),
            "check",
            copy::drift::MARK_ALL,
            ButtonKind::Normal,
            can,
            cx,
        );
        let bar_height = control::FIELD_HEIGHT.max(control::ICON_BUTTON_SIZE);
        let mut bar = view::row(part(3))
            .width(column)
            .height(bar_height)
            .gap(spacing::SM)
            .padding_xy(spacing::LG, 0.0)
            .children([heading, spacer, mark_all]);
        bar.style.align_items = AlignItems::CENTER;
        let lines: Vec<View> = items
            .iter()
            .map(|item| {
                let id = id_of(&item.key);
                let ago =
                    parse_iso(&item.first_seen).map_or_else(String::new, |at| clock::ago(now, at));
                let meta_width = ago.chars().count() as f32 * theme.type_scale.caption * 0.58;
                let meta = view::text(
                    Key::indexed("barita-drift-ago", id),
                    &ago,
                    style(
                        theme.type_scale.caption,
                        Weight::Regular,
                        true,
                        Role::TextFaint,
                    ),
                );
                let mark = icon_button(
                    Self::mark_key(item),
                    "check",
                    Label::new(copy::drift::MARK_ONE),
                    can,
                    cx,
                );
                line(
                    PREFIX,
                    Line {
                        id,
                        icon: copy::drift::icon(&item.kind),
                        badge: None,
                        tone: Tone::Plain,
                        title: format!(
                            "{} {}",
                            copy::drift::kind(&item.kind),
                            copy::drift::subject(&item.kind, &item.subject)
                        ),
                        sub: Some(copy::drift::detail(&item.detail).to_owned()),
                        trailing: vec![meta, mark],
                        trail: meta_width + spacing::MD + control::ICON_BUTTON_SIZE,
                        interactive: false,
                        selected: false,
                    },
                    inner,
                    theme,
                )
            })
            .collect();
        let total = bar_height
            + card_height(items.len(), TALL_ROW)
            + note_height(copy::drift::HINT, column, theme)
            + 2.0 * BLOCK_GAP;
        let content = view::col(Key::named("barita-drift-content"))
            .width(column)
            .gap(BLOCK_GAP)
            .child(bar)
            .child(plate(Key::named("barita-drift-card"), lines, column, cx))
            .child(hint(
                Key::named("barita-drift-hint"),
                "info",
                copy::drift::HINT,
                column,
                theme,
            ));
        self.scroll.view(Self::page_key(), content, total, height)
    }
}
