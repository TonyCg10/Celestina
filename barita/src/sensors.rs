//! The sensors page: what uses the microphone, the camera or the screen now.

use calisto_client::{Area, SensorItem, SensorKind};
use celestina_app::{TickCx, UiEvent, View, ViewCx};
use celestina_paint::Role;
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key};

use crate::{
    clock::{self, parse_iso},
    copy,
    source::{self, Env},
    widgets::{
        card_height, chip, chip_width, column_width, hint, id_of, label, line, note_height,
        page_area, plate, Line, Scroller, Tone, BLOCK_GAP, LABEL_HEIGHT, TALL_ROW,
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
        let (width, height) = page_area(cx.size);
        let column = column_width(width);
        let inner = column - 2.0 * spacing::CARD_INSET;
        let area = env.source.area(Area::Sensors);
        let items = source::sensors(&area);
        let now = env.now();
        let mut content = view::col(Key::named("barita-sensors-content"))
            .width(column)
            .gap(BLOCK_GAP);
        let mut total = 0.0;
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
                        trail: 0.0,
                        interactive: false,
                        selected: false,
                    },
                    inner,
                    theme,
                )]
            } else {
                used.iter()
                    .map(|item| {
                        let id = id_of(&item.key);
                        let ago = parse_iso(&item.since).map(|at| clock::ago(now, at));
                        let tag = chip(
                            Key::indexed("barita-sensors-chip", id),
                            Key::indexed("barita-sensors-chip-text", id),
                            copy::sensors::IN_USE,
                            Role::BadgeAccentFill,
                            theme,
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
                                trailing: vec![tag],
                                trail: chip_width(copy::sensors::IN_USE, theme),
                                interactive: false,
                                selected: false,
                            },
                            inner,
                            theme,
                        )
                    })
                    .collect()
            };
            let row_height = if used.is_empty() {
                spacing::ROW_HEIGHT
            } else {
                TALL_ROW
            };
            total += LABEL_HEIGHT + card_height(rows.len(), row_height) + 2.0 * BLOCK_GAP;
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
        total += note_height(copy::sensors::HINT, column, theme);
        content = content.child(hint(
            Key::named("barita-sensors-hint"),
            "info",
            copy::sensors::HINT,
            column,
            theme,
        ));
        self.scroll.view(Self::page_key(), content, total, height)
    }
}
