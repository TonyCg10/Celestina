//! The capsule shadow on the Island's surface (IDN-4): the bar's capsules and
//! the Island's rect cast it, a page does not, and its layer stays near the
//! bar instead of covering the whole surface.

use super::*;

fn rects(casters: &[Caster]) -> Vec<(Rect, f32)> {
    casters.iter().map(|c| (c.rect, c.radius)).collect()
}

#[test]
fn at_rest_every_painted_capsule_and_the_island_cast_whole() {
    let (island, now) = level_island();
    let casters = island.shadow_casters(now);
    assert!(casters.len() > 1, "the bar's capsules and the Island");
    assert_eq!(rects(&casters), island.shapes(now), "the painted shapes");
    assert!(casters.iter().all(|c| c.weight == 1.0), "{casters:?}");
}

#[test]
fn a_capsule_fading_in_casts_at_its_glass_opacity() {
    let (island, t0) = bar_island(1920.0);
    let bar = island.bar.as_ref().expect("the bar");
    let painted = bar.painted_capsules(t0 + ms(50));
    let casters = island.shadow_casters(t0 + ms(50));
    for (rect, opacity) in painted {
        let c = casters
            .iter()
            .find(|c| c.rect == rect)
            .expect("each capsule casts");
        assert_eq!(c.weight, opacity);
    }
}

#[test]
fn the_island_stops_casting_as_it_grows_into_a_page() {
    let (mut island, t0) = level_island();
    let island_rect = |island: &Island, now: Instant| {
        let rect = island.state.rect(now, island.size.0);
        island
            .shadow_casters(now)
            .into_iter()
            .find(|c| c.rect == rect)
            .map(|c| c.weight)
    };
    island.open(PageId::ACTIVITY, t0);
    let mid = t0 + ms(100);
    let weight = island_rect(&island, mid).expect("still a shape");
    assert!(weight > 0.0 && weight < 1.0, "{weight}");
    let open = grow(&mut island, t0);
    let weight = island_rect(&island, open).expect("the page is a shape");
    assert!(weight < 1e-3, "a page casts none: {weight}");
    let bar = island.bar.as_ref().expect("the bar");
    assert_eq!(
        island.shadow_casters(open).len(),
        bar.painted_capsules(open).len() + 1,
        "the capsules still cast"
    );
}

#[test]
fn a_menus_drop_does_not_cast_and_its_capsule_does() {
    let (mut island, t0) = level_island();
    assert!(open_on(&mut island, volume(), t0));
    let now = t0 + ms(350);
    step(&mut island, now);
    let paths = island.prepare_glass(now);
    let joined = paths.iter().find(|p| p.joined == Some(3)).expect("a drop");
    let capsule = island
        .bar
        .as_ref()
        .and_then(|bar| bar.capsule_extent(3, now))
        .expect("the capsule");
    let casters = island.shadow_casters(now);
    assert!(casters.iter().any(|c| c.rect == capsule && c.weight == 1.0));
    // Nothing casts from the window: every caster is a capsule or the
    // Island, whose shapes the regions already hold.
    assert_eq!(rects(&casters), island.shapes(now));
    assert!(
        !joined.windows.is_empty() || !joined.liquid.is_empty(),
        "the drop hangs below"
    );
}

#[test]
fn the_shadow_layer_stays_near_the_bar_at_rest() {
    let (island, now) = level_island();
    let shadow = island.theme.shadow.capsule;
    let layer = shadow
        .layer(&island.shadow_casters(now), Rect::whole(island.size))
        .expect("the bar casts");
    let lowest = island
        .shapes(now)
        .iter()
        .map(|(r, _)| r.y + r.h)
        .fold(0.0, f32::max);
    let reach = shadow.offset_y + 3.0 * shadow.sigma();
    assert!(layer.y + layer.h <= lowest + reach + 32.0, "{layer:?}");
    assert!(
        layer.h < island.size.1 / 2.0,
        "{layer:?} of {:?}",
        island.size
    );
}
