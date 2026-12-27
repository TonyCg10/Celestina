//! Sensores against the scripted chips: a card per chip, a row per channel,
//! the session's extremes and the kernel's limit beside the value, and a chip
//! or the whole listing vanishing mid-session.

use crate::tests::{measure, texts};
use std::time::Instant;

use celestina_app::{ControlSurface, SurfaceLook};
use celestina_paint::Theme;
use celestina_ui::{KeyMods, ListKey, Tree, UiEvent, View};
use hematita_core::sensors::{Channel, ChannelKind, Chip};
use hematita_engine::sampler::{Reason, ReasonKind, Section, SensorSnapshot, Snapshot};

use super::{number, Load, Sensors};
use crate::{copy, fake::Script};

const WINDOW: (f32, f32) = (1000.0, 680.0);

fn built(page: &Sensors) -> View {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WINDOW,
        text_scale: 1.0,
        reduced_motion: true,
    };
    surface.build(&look, &tree, Instant::now(), |cx| page.view(cx))
}

fn laid_out(page: &Sensors) -> Tree {
    let mut tree = Tree::new(true, &Theme::dark());
    tree.apply(built(page), Instant::now());
    tree.layout_measured(WINDOW, measure);
    tree
}

fn shown(page: &Sensors) -> Vec<String> {
    let mut out = Vec::new();
    texts(&built(page), &mut out);
    out
}

fn with_chips(chips: Vec<Chip>, generation: u64) -> Snapshot {
    let mut snapshot = Script::new().next_snapshot();
    snapshot.generation = generation;
    snapshot.sensors = Section::Available(SensorSnapshot { chips });
    snapshot
}

fn channel(kind: ChannelKind, index: u32, label: &str, value: f64) -> Channel {
    Channel {
        kind,
        index,
        label: label.to_owned(),
        value,
        limit_max: None,
        limit_crit: None,
    }
}

fn chip(key: &str, name: &str, channels: Vec<Channel>) -> Chip {
    Chip {
        key: key.to_owned(),
        name: name.to_owned(),
        channels,
    }
}

#[test]
fn a_card_per_chip_and_a_row_per_channel() {
    let mut script = Script::new();
    let snapshot = script.next_snapshot();
    assert!(
        matches!(&snapshot.sensors, Section::Available(_)),
        "the script's chips are readable"
    );
    let Section::Available(SensorSnapshot { chips }) = &snapshot.sensors else {
        return;
    };
    let mut page = Sensors::new();
    assert!(page.weave(&snapshot));
    assert_eq!(page.cards().len(), chips.len());
    for (card, chip) in page.cards().iter().zip(chips) {
        assert_eq!(card.rows.len(), chip.channels.len(), "{}", chip.key);
    }
    let tree = laid_out(&page);
    for chip in chips {
        assert!(
            tree.node_by_key(Sensors::card_key(&chip.key)).is_some(),
            "card of {}",
            chip.key
        );
        for channel in &chip.channels {
            assert!(
                tree.node_by_key(Sensors::row_key(&chip.key, channel.kind, channel.index))
                    .is_some(),
                "row {} {:?} {}",
                chip.key,
                channel.kind,
                channel.index
            );
        }
    }
    // The titles are the driver's words, with the driver's own name after.
    let words = shown(&page);
    assert!(
        words.iter().any(|w| w.starts_with("PROCESADOR")),
        "{words:?}"
    );
    assert!(
        words
            .iter()
            .any(|w| w.starts_with(&copy::sensors::chip_title("amdgpu", 1, 1).to_uppercase()[..6])),
        "{words:?}"
    );
}

#[test]
fn two_chips_of_one_driver_are_numbered_and_one_is_not() {
    let mut page = Sensors::new();
    page.weave(&with_chips(
        vec![
            chip("hwmon1", "nvme", vec![]),
            chip("hwmon2", "nvme", vec![]),
            chip("hwmon3", "k10temp", vec![]),
            chip("hwmon4", "strange", vec![]),
        ],
        1,
    ));
    let titles: Vec<&str> = page.cards().iter().map(|c| c.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Disco NVMe 1 · nvme",
            "Disco NVMe 2 · nvme",
            "Procesador · k10temp",
            "strange"
        ]
    );
}

#[test]
fn extremes_and_limit_show_beside_the_value() {
    let hot = |value: f64| {
        let mut temp = channel(ChannelKind::Temperature, 1, "Tctl", value);
        temp.limit_crit = Some(100.0);
        let mut power = channel(ChannelKind::Power, 1, "PPT", 40.0);
        power.limit_max = Some(100.0);
        let fan = channel(ChannelKind::Fan, 1, "", 1200.0);
        vec![chip("hwmon1", "k10temp", vec![temp, power, fan])]
    };
    let mut page = Sensors::new();
    page.weave(&with_chips(hot(50.0), 1));
    page.weave(&with_chips(hot(65.5), 2));
    page.weave(&with_chips(hot(42.0), 3));
    let rows = &page.cards()[0].rows;
    let temp = &rows[0];
    assert_eq!(temp.label, "CPU (control)");
    assert_eq!(temp.value, "42,0 °C");
    assert_eq!(temp.extremes, copy::sensors::extremes("42,0", "65,5"));
    assert_eq!(temp.limit, copy::sensors::critical("100,0 °C"));
    let detail = format!(
        "{} · {}",
        copy::sensors::extremes("42,0", "65,5"),
        copy::sensors::critical("100,0 °C")
    );
    assert_eq!(temp.detail(), detail);
    assert_eq!(temp.load, Load::Normal);
    // A power channel's limit is its cap, worded as a limit.
    assert_eq!(rows[1].limit, copy::sensors::limit("100,0 W"));
    // A channel with no label is its kind and number; no limit, no tail.
    assert_eq!(rows[2].label, "Ventilador 1");
    assert_eq!(rows[2].value, "1200 rpm");
    assert_eq!(rows[2].limit, "");
    assert_eq!(rows[2].detail(), rows[2].extremes);
    // The words are on the page, the value beside them.
    let words = shown(&page);
    let detail = temp.detail();
    for want in [
        "42,0 °C".to_owned(),
        detail,
        copy::sensors::label_word("Tctl"),
    ] {
        assert!(words.contains(&want), "{want}: {words:?}");
    }
    // Hot enough reads as a load: 93 % of the critical limit is critical.
    page.weave(&with_chips(hot(93.0), 4));
    assert_eq!(page.cards()[0].rows[0].load, Load::Critical);
    page.weave(&with_chips(hot(85.0), 5));
    assert_eq!(page.cards()[0].rows[0].load, Load::Elevated);
    assert_eq!(number(ChannelKind::Voltage, 3.3), "3,300");
}

#[test]
fn a_vanished_chip_reads_unavailable() {
    let two = |a: f64, b: f64| {
        vec![
            chip(
                "hwmon1",
                "k10temp",
                vec![channel(ChannelKind::Temperature, 1, "Tctl", a)],
            ),
            chip(
                "hwmon2",
                "amdgpu",
                vec![channel(ChannelKind::Temperature, 1, "edge", b)],
            ),
        ]
    };
    let mut page = Sensors::new();
    page.weave(&with_chips(two(50.0, 60.0), 1));
    assert_eq!(page.cards().len(), 2);
    // One chip is unbound: its card goes, the other keeps updating.
    let one = vec![two(55.0, 0.0).remove(0)];
    assert!(page.weave(&with_chips(one, 2)));
    assert_eq!(page.cards().len(), 1);
    assert_eq!(
        page.cards()[0].rows[0].extremes,
        copy::sensors::extremes("50,0", "55,0")
    );
    // The index comes back as another device: it starts fresh extremes.
    page.weave(&with_chips(two(55.0, 20.0), 3));
    assert_eq!(
        page.cards()[1].rows[0].extremes,
        copy::sensors::extremes("20,0", "20,0")
    );
    // The whole listing cannot be read: one sentence, no cards, no panic.
    let mut gone = Script::new().next_snapshot();
    gone.sensors = Section::Unavailable(Reason {
        kind: ReasonKind::Unreadable,
        path: "/sys/class/hwmon".to_owned(),
    });
    assert!(page.weave(&gone));
    assert!(page.cards().is_empty());
    assert_eq!(page.unavailable(), Some("/sys/class/hwmon"));
    let words = shown(&page);
    assert!(
        words.contains(&"No se pudo leer /sys/class/hwmon".to_owned()),
        "{words:?}"
    );
    // The same failure again changes nothing to redraw.
    assert!(!page.weave(&gone));
    // It reads again: the cards are back.
    page.weave(&with_chips(two(52.0, 21.0), 5));
    assert_eq!(page.cards().len(), 2);
    assert_eq!(page.unavailable(), None);
}

#[test]
fn the_arrows_cross_the_list_card_by_card() {
    let mut page = Sensors::new();
    page.weave(&Script::new().next_snapshot());
    let key = |page: &mut Sensors, listkey| {
        page.handle(&UiEvent::Key(page.list_key(), listkey, KeyMods::default()))
    };
    assert_eq!(page.cursor(), None);
    assert!(key(&mut page, ListKey::Down));
    assert_eq!(page.cursor(), Some(0));
    assert!(key(&mut page, ListKey::End));
    assert_eq!(page.cursor(), Some(page.cards().len() - 1));
    assert!(!key(&mut page, ListKey::Down), "the last card stays");
}

#[test]
fn each_kind_reads_in_its_own_accent() {
    let kinds = [
        ChannelKind::Temperature,
        ChannelKind::Fan,
        ChannelKind::Voltage,
        ChannelKind::Power,
        ChannelKind::Current,
    ];
    let roles: Vec<String> = kinds
        .iter()
        .map(|kind| format!("{:?}", super::kind_role(*kind)))
        .collect();
    let mut unique = roles.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), kinds.len(), "{roles:?}");
}

#[test]
fn a_card_is_as_wide_as_the_page_so_the_value_shows() {
    let mut script = Script::new();
    let snapshot = script.next_snapshot();
    let mut page = Sensors::new();
    assert!(page.weave(&snapshot));
    let tree = laid_out(&page);
    let (page_width, _) =
        crate::processes::table::page_area(&celestina_paint::Theme::dark(), WINDOW);
    let Section::Available(SensorSnapshot { chips }) = &snapshot.sensors else {
        return;
    };
    let card = chips
        .first()
        .and_then(|chip| tree.node_by_key(Sensors::card_key(&chip.key)));
    assert!(card.is_some(), "the first chip has a card");
    let width = card.map(|id| tree.rect(id).w).unwrap_or_default();
    assert!(
        (width - page_width).abs() < 1.0,
        "the card is {width} wide, the page {page_width}"
    );
}
