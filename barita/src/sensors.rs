//! The sensors page: what uses the microphone, the camera or the screen now.

use calisto_client::{Area, SensorItem, SensorKind};
use celestina_app::{TickCx, UiEvent, View, ViewCx};
use celestina_paint::Role;
use celestina_ui::{view, Key};

use crate::{
    clock::{self, parse_iso},
    copy,
    source::{self, Env},
    widgets::{
        column_width, id_of, label, line, note, page_area, plate, tag, Line, Scroller, Tone,
    },
};

const PREFIX: &str = "barita-sensors";
const KINDS: [SensorKind; 3] = [
    SensorKind::Microphone,
    SensorKind::Camera,
    SensorKind::Screen,
];

#[derive(Debug, Default)]
pub struct Sensors {
    scroll: Scroller,
}

fn icon_of(kind: &SensorKind, idle: bool) -> &'static str {
    match (kind, idle) {
        (SensorKind::Microphone, false) => "mic",
        (SensorKind::Microphone, true) => "mic-off",
        (SensorKind::Camera, _) => "camera",
        _ => "monitor",
    }
}

impl Sensors {
    pub fn new() -> Sensors {
        Sensors::default()
    }

    fn page_key() -> Key {
        Key::named("barita-sensors-page")
    }

    pub fn event(&mut self, ev: &UiEvent) -> bool {
        self.scroll.event(ev)
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.tick(Self::page_key(), cx);
    }

    /// How many sensors are in use now.
    pub fn in_use(env: &Env) -> u32 {
        source::sensors(&env.source.area(Area::Sensors)).len() as u32
    }

    pub fn status(env: &Env) -> Option<String> {
        Some(copy::status::sensors(Self::in_use(env)))
    }

    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(cx);
        let column = column_width(width);
        let inner = column - 2.0 * cx.theme.metrics.plate_padding;
        let area = env.source.area(Area::Sensors);
        let items = source::sensors(&area);
        let now = env.now();
        let mut content = view::col(Key::named("barita-sensors-content"))
            .width(column)
            .gap(theme.spacing.sm);
        for (index, kind) in KINDS.iter().enumerate() {
            let used: Vec<&&SensorItem> = items.iter().filter(|item| &item.kind == kind).collect();
            let rows: Vec<View> = if used.is_empty() {
                vec![line(
                    PREFIX,
                    Line {
                        id: index as u64,
                        icon: icon_of(kind, true),
                        badge: None,
                        tone: Tone::Plain,
                        title: copy::sensors::idle(kind).to_owned(),
                        sub: None,
                        trailing: Vec::new(),
                        interactive: false,
                        selected: false,
                    },
                    cx,
                )
                .width(inner)]
            } else {
                used.iter()
                    .map(|item| {
                        let id = id_of(&item.key);
                        let ago = parse_iso(&item.since).map(|at| clock::ago(now, at));
                        let chip = tag(
                            Key::indexed("barita-sensors-chip", id),
                            copy::sensors::IN_USE,
                            Role::BadgeAccentFill,
                            cx,
                        );
                        line(
                            PREFIX,
                            Line {
                                id,
                                icon: icon_of(kind, false),
                                badge: None,
                                tone: Tone::Live,
                                title: item.app.name.clone(),
                                sub: Some(copy::sensors::detail(
                                    ago.as_deref(),
                                    &item.via,
                                    item.pid,
                                )),
                                trailing: vec![chip],
                                interactive: false,
                                selected: false,
                            },
                            cx,
                        )
                        .width(inner)
                    })
                    .collect()
            };
            content = content
                .child(label(
                    Key::indexed("barita-sensors-label", index as u64),
                    copy::sensors::heading(kind),
                    cx,
                ))
                .child(plate(
                    Key::indexed("barita-sensors-card", index as u64),
                    rows,
                    column,
                    cx,
                ));
        }
        content = content.child(
            note(
                Key::named("barita-sensors-hint"),
                "info",
                copy::sensors::HINT,
                cx,
            )
            .width(column),
        );
        self.scroll.view(Self::page_key(), content, height)
    }
}
