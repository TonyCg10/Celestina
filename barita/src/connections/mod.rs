//! Conexiones: the applications that talk to the network beside the detail of one (what is new,
//! today's destinations, the notice switch, how Calisto recognises it). The changes are Calisto's
//! `act` (`destination_ack`, `connection_notify`) and `undo`.

mod detail;
mod list;
pub mod states;

#[cfg(test)]
mod tests;

use std::{cell::RefCell, sync::Arc};

use calisto_client::{
    Action, ActionKind, Area, AreaState, AreaView, CallError, ConnectionItem, DestinationItem,
    Link, ResultStatus, Source,
};
use celestina_app::{
    nav::{self, NavMode},
    wheel_key, AppCx, Notice, NoticeAction, NoticeKind, TickCx, UiEvent, View, ViewCx,
};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key};

use crate::{
    app::{Message, Section},
    clock::parse_iso,
    copy,
    source::{self, Acted, Env},
    widgets::{blank, column_width, hint, note_height, page_area, Scroller},
};

/// `UiEvent::NoticeAction` id of «Deshacer» on this page's notices.
pub const UNDO: u32 = 3;

/// How a call is made.
#[derive(Clone, Debug)]
enum Run {
    Act(Vec<Action>),
    Undo(String),
}

/// A call on its way to a worker.
pub struct Job {
    source: Arc<dyn Source>,
    tag: u64,
    run: Run,
}

impl Job {
    /// Asks Calisto. Blocks until it answers: a worker's.
    pub fn run(self) -> Acted {
        let result = match &self.run {
            Run::Act(actions) => self.source.act(actions, false),
            Run::Undo(id) => self.source.undo(id),
        };
        Acted {
            section: Section::Connections,
            tag: self.tag,
            result,
        }
    }
}

/// The call in flight: the page waits for it before it takes another.
#[derive(Debug)]
struct Inflight {
    tag: u64,
    /// What the notice says when it worked; `None` for an undo.
    said: Option<String>,
}

/// What a worker's answer asks the window to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Said { text: String, undoable: bool },
    Failed(String),
    Quiet,
}

/// What an event did.
pub struct Handled {
    pub taken: bool,
    pub job: Option<Job>,
}

impl Handled {
    const TAKEN: Handled = Handled {
        taken: true,
        job: None,
    };
    const IGNORED: Handled = Handled {
        taken: false,
        job: None,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Pane {
    #[default]
    List,
    Detail,
}

/// The page's state: its search, the selection and the call it waits for.
#[derive(Debug, Default)]
pub struct Connections {
    query: String,
    selected: Option<String>,
    pane: Pane,
    list_scroll: Scroller,
    detail_scroll: Scroller,
    inflight: Option<Inflight>,
    undo_id: Option<String>,
    next_tag: u64,
    /// The application whose destinations the source follows now.
    focused: RefCell<Option<String>>,
}

/// The line the detail shows while the followed destinations are not ready: loading until the
/// first snapshot, else that they cannot be read now.
fn waiting_line(view: &AreaView) -> Option<&'static str> {
    match view.state {
        AreaState::Ready => None,
        AreaState::Starting => Some(copy::connections::LOADING_DESTINATIONS),
        AreaState::Unavailable if view.reason.is_none() => {
            Some(copy::connections::LOADING_DESTINATIONS)
        }
        _ => Some(copy::connections::DESTINATIONS_UNAVAILABLE),
    }
}

fn can(env: &Env, kind: &ActionKind) -> bool {
    env.source.actions().contains(kind)
}

/// The destinations of `app` that the source holds now.
fn destinations_of(env: &Env, app: &str) -> Vec<DestinationItem> {
    let area = env.source.area(Area::Destinations);
    source::destinations(&area)
        .into_iter()
        .filter(|d| d.app == app)
        .cloned()
        .collect()
}

impl Connections {
    pub fn new() -> Connections {
        Connections::default()
    }

    /// The top bar's line after the title.
    pub fn status(env: &Env) -> Option<String> {
        let area = env.source.area(Area::Connections);
        let items = source::connections(&area);
        let destinations: u32 = items.iter().map(|item| item.destinations).sum();
        let new: u32 = items.iter().map(|item| item.new).sum();
        let learning = items.iter().any(|item| item.learning_until.is_some());
        Some(copy::connections::status(
            u32::try_from(items.len()).unwrap_or(u32::MAX),
            destinations,
            new,
            learning,
        ))
    }

    /// Selects application `key` and shows its detail; an item that has not arrived yet is chosen
    /// when it does.
    pub fn open_app(&mut self, key: String) {
        self.selected = Some(key);
        self.pane = Pane::Detail;
        self.query.clear();
        self.detail_scroll = Scroller::default();
    }

    /// The application every new destination belongs to, when it is one.
    pub fn sole_new_app(env: &Env) -> Option<String> {
        let area = env.source.area(Area::Connections);
        let items = source::connections(&area);
        let mut with_new = items.iter().filter(|item| item.new > 0);
        let first = with_new.next()?;
        with_new.next().is_none().then(|| list::name_of(first))
    }

    /// How many destinations are new, for the side list's count.
    pub fn new_count(env: &Env) -> u32 {
        let area = env.source.area(Area::Connections);
        source::connections(&area).iter().map(|item| item.new).sum()
    }

    /// The application the detail shows: the person's pick while it exists, else the one already
    /// shown (so a reorder of the list does not move the detail), else the list's first.
    fn current<'a>(&self, items: &'a [ConnectionItem]) -> Option<&'a ConnectionItem> {
        let find = |key: &str| items.iter().find(|item| item.key == key);
        self.selected
            .as_deref()
            .and_then(find)
            .or_else(|| self.focused.borrow().as_deref().and_then(find))
            .or_else(|| items.first())
    }

    /// Asks the source to follow the destinations of `key`; it does nothing when it already does.
    fn follow(&self, env: &Env, key: Option<&str>) {
        let mut focused = self.focused.borrow_mut();
        if focused.as_deref() != key {
            env.source.focus_destinations(key);
            *focused = key.map(str::to_owned);
        }
    }

    /// The page is left: no destinations are followed.
    pub fn leave(&self, env: &Env) {
        self.follow(env, None);
    }

    /// Whether a call is waiting for its answer.
    pub fn busy(&self) -> bool {
        self.inflight.is_some()
    }

    fn start(&mut self, env: &Env, run: Run, said: Option<String>) -> Job {
        self.next_tag += 1;
        self.inflight = Some(Inflight {
            tag: self.next_tag,
            said,
        });
        Job {
            source: Arc::clone(&env.source),
            tag: self.next_tag,
            run,
        }
    }

    /// What an event does to the page: the state it changes and the call it starts.
    pub fn handle(&mut self, ev: &UiEvent, env: &Env, search: Option<&str>) -> Handled {
        match ev {
            UiEvent::NoticeAction(id) if *id == UNDO => {
                let free = self.inflight.is_none() && env.source.link() == Link::Ready;
                let job = if free {
                    self.undo_id
                        .take()
                        .map(|id| self.start(env, Run::Undo(id), None))
                } else {
                    None
                };
                Handled { taken: true, job }
            }
            UiEvent::FieldChanged(id) if *id == detail::SEARCH => {
                if let Some(text) = search {
                    text.clone_into(&mut self.query);
                }
                Handled::TAKEN
            }
            UiEvent::Scroll(key, _, _) => {
                let items = list::items(env);
                let in_list = *key == wheel_key(list::list_key())
                    || items.iter().any(|item| list::row_key(&item.key) == *key);
                let used = if in_list {
                    self.list_scroll.event(ev)
                } else {
                    self.detail_scroll.event(ev)
                };
                Handled {
                    taken: used,
                    job: None,
                }
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key, env),
            _ => Handled::IGNORED,
        }
    }

    /// A click or activation: a row, the back button, or one of the detail's controls.
    fn pressed(&mut self, key: Key, env: &Env) -> Handled {
        let items = list::items(env);
        if let Some(item) = items.iter().find(|item| list::row_key(&item.key) == key) {
            self.open_app(item.key.clone());
            return Handled::TAKEN;
        }
        if key == detail::back_key() {
            self.pane = Pane::List;
            return Handled::TAKEN;
        }
        let Some(item) = self.current(&items) else {
            return Handled::IGNORED;
        };
        let free = self.inflight.is_none();
        let ack = free && can(env, &ActionKind::DestinationAck);
        let notify = free && can(env, &ActionKind::ConnectionNotify);
        let found = if key == detail::know_all_key() && ack && item.new > 0 {
            Some((
                Action::DestinationAck {
                    app: item.key.clone(),
                    keys: None,
                },
                copy::connections::marked(item.new),
            ))
        } else if let Some(d) = ack
            .then(|| destinations_of(env, &item.key))
            .and_then(|ds| ds.into_iter().find(|d| d.new && detail::know_key(d) == key))
        {
            Some((
                Action::DestinationAck {
                    app: item.key.clone(),
                    keys: Some(vec![d.key.clone()]),
                },
                copy::connections::marked(1),
            ))
        } else if key == detail::notify_key() && notify {
            let on = !item.notify;
            Some((
                Action::ConnectionNotify {
                    app: item.key.clone(),
                    on: (on != item.notify_default).then_some(on),
                },
                copy::connections::notify_changed(&list::name_of(item), on),
            ))
        } else {
            None
        };
        match found {
            Some((action, said)) => Handled {
                taken: true,
                job: Some(self.start(env, Run::Act(vec![action]), Some(said))),
            },
            None => Handled::IGNORED,
        }
    }

    /// A click, a key or a field change reached the page; true when it was the page's.
    pub fn event(&mut self, ev: &UiEvent, env: &Env, cx: &mut AppCx<'_>) -> bool {
        let search = match ev {
            UiEvent::FieldChanged(id) if *id == detail::SEARCH => {
                cx.field_text(detail::SEARCH).map(str::to_owned)
            }
            _ => None,
        };
        let handled = self.handle(ev, env, search.as_deref());
        if let Some(job) = handled.job {
            let started = env.workers.spawn(move || job.run(), Message::Acted);
            if !matches!(started, Ok(true)) {
                self.inflight = None;
                cx.show_notice(Notice {
                    icon: "circle-alert",
                    text: calisto_client::copy::call_error(&CallError::Dropped),
                    kind: NoticeKind::Error,
                });
            }
        }
        handled.taken
    }

    /// What a worker's answer means: it keeps the undo and says what happened.
    pub fn settle(&mut self, acted: Acted) -> Outcome {
        let Some(inflight) = self.inflight.take_if(|call| call.tag == acted.tag) else {
            return Outcome::Quiet;
        };
        let undo = inflight.said.is_none();
        let result = match acted.result {
            Ok(result) => result,
            Err(error) => return Outcome::Failed(calisto_client::copy::call_error(&error)),
        };
        match result.status {
            ResultStatus::Applied => {
                self.undo_id = if undo { None } else { result.undo_id.clone() };
                Outcome::Said {
                    text: inflight
                        .said
                        .unwrap_or_else(|| copy::drift::UNDONE.to_owned()),
                    undoable: self.undo_id.is_some(),
                }
            }
            ResultStatus::Already => Outcome::Quiet,
            status => Outcome::Failed(
                calisto_client::copy::reason(&status, result.reason.as_ref()).to_owned(),
            ),
        }
    }

    /// A worker that ran a call of this page answered.
    pub fn acted(&mut self, acted: Acted, cx: &mut AppCx<'_>) {
        match self.settle(acted) {
            Outcome::Said { text, undoable } => {
                let notice = Notice {
                    icon: "check",
                    text,
                    kind: NoticeKind::Info,
                };
                if undoable {
                    cx.show_notice_with_action(
                        notice,
                        NoticeAction {
                            label: copy::drift::UNDO.to_owned(),
                            id: UNDO,
                        },
                    );
                } else {
                    cx.show_notice(notice);
                }
            }
            Outcome::Failed(text) => cx.show_notice(Notice {
                icon: "circle-alert",
                text,
                kind: NoticeKind::Error,
            }),
            Outcome::Quiet => {}
        }
    }

    /// Time passes: scrolls glide.
    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.list_scroll.tick(list::list_key(), cx);
        self.detail_scroll.tick(detail::detail_key(), cx);
    }

    /// The line over the page while Calisto still learns what is usual: the latest end, as a day.
    fn learning_line(env: &Env, items: &[ConnectionItem]) -> Option<String> {
        let until = items
            .iter()
            .filter_map(|item| item.learning_until.as_deref())
            .filter_map(parse_iso)
            .max()?;
        Some(copy::connections::learn_bar(&env.zone.day(until)))
    }

    /// The page's content, in the room beside the side list.
    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(cx.size);
        let items = list::items(env);
        let current = self.current(&items);
        self.follow(env, current.map(|item| item.key.as_str()));
        let Some(current) = current else {
            return blank(
                "barita-conn-empty",
                "wifi",
                copy::connections::EMPTY_TITLE,
                copy::connections::EMPTY_TEXT,
                Vec::new(),
                (width, height),
                theme,
            );
        };
        let learn = Self::learning_line(env, &items);
        let learn_height = learn
            .as_deref()
            .map_or(0.0, |text| note_height(text, width, theme) + spacing::SM);
        let height = (height - learn_height).max(0.0);
        let rail = nav::mode(cx.size.0) == NavMode::Rail;
        let body = view::row(Key::named("barita-conn-body"))
            .size(width, height)
            .gap(spacing::SM);
        let body = if rail {
            match self.pane {
                Pane::Detail => body.child(self.detail_pane(env, current, width, height, true, cx)),
                Pane::List => body.child(self.list_pane(
                    &items,
                    Some(current),
                    column_width(width),
                    height,
                    true,
                    cx,
                )),
            }
        } else {
            let list_width = list::WIDTH.min(width / 2.0);
            let detail_width = column_width(width - list_width - spacing::SM);
            body.child(self.list_pane(&items, Some(current), list_width, height, false, cx))
                .child(self.detail_pane(env, current, detail_width, height, false, cx))
        };
        let mut page = view::col(Key::named("barita-conn-page"))
            .size(width, height + learn_height)
            .gap(spacing::SM);
        if let Some(text) = learn {
            page = page.child(hint(
                Key::named("barita-conn-learning"),
                "hourglass",
                &text,
                width,
                theme,
            ));
        }
        page.child(body)
    }

    fn list_pane(
        &self,
        items: &[ConnectionItem],
        selected: Option<&ConnectionItem>,
        width: f32,
        height: f32,
        push: bool,
        cx: &ViewCx<'_>,
    ) -> View {
        let (rows, total) = list::view_rows(
            items,
            selected.map(|item| item.key.as_str()),
            push,
            width,
            cx,
        );
        let content = view::col(Key::named("barita-conn-list-content"))
            .width(width)
            .gap(spacing::SM)
            .children(rows);
        view::col(Key::named("barita-conn-left"))
            .width(width)
            .child(
                self.list_scroll
                    .view(list::list_key(), content, total, height),
            )
    }

    fn detail_pane(
        &self,
        env: &Env,
        item: &ConnectionItem,
        width: f32,
        height: f32,
        narrow: bool,
        cx: &ViewCx<'_>,
    ) -> View {
        let theme = cx.theme;
        let facts = detail::Facts {
            can_ack: self.inflight.is_none() && can(env, &ActionKind::DestinationAck),
            can_notify: self.inflight.is_none() && can(env, &ActionKind::ConnectionNotify),
            now: env.now(),
            zone: &env.zone,
            waiting: waiting_line(&env.source.area(Area::Destinations)),
        };
        let destinations = destinations_of(env, &item.key);
        let back = narrow.then(|| detail::back_button(cx));
        let head = detail::head(item, back, width, cx);
        let (views, mut total) = detail::body(item, &destinations, &self.query, &facts, width, cx);
        let mut content = view::col(Key::named("barita-conn-detail-content"))
            .width(width)
            .gap(spacing::SM);
        if env.source.link() == Link::ReadOnly {
            content = content.child(hint(
                Key::named("barita-conn-read-only"),
                "info",
                copy::connections::READ_ONLY_LINE,
                width,
                theme,
            ));
            total += note_height(copy::connections::READ_ONLY_LINE, width, theme) + spacing::SM;
        }
        let viewport = (height - detail::HEAD - spacing::SM).max(0.0);
        view::col(Key::named("barita-conn-detail-pane"))
            .width(width)
            .gap(spacing::SM)
            .child(head)
            .child(self.detail_scroll.view(
                detail::detail_key(),
                content.children(views),
                total,
                viewport,
            ))
    }
}
