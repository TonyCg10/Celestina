//! Where the chooser draws each monitor: the desk's layout scaled down, and
//! which monitor an arrow key goes to.

use celestina_app::Rect;
use celestina_ui::ListKey;
use selenita_core::niri::Output;

/// The most a logical pixel shrinks to, so one or two monitors do not fill the
/// window. Token candidate: no token names it.
const MAX_SCALE: f64 = 0.075;

/// Each output's start and end on one axis.
fn spans(outputs: &[Output], vertical: bool) -> Vec<(f64, f64)> {
    outputs
        .iter()
        .map(|output| {
            let area = output.logical;
            let (start, length) = if vertical {
                (area.y, area.h)
            } else {
                (area.x, area.w)
            };
            (f64::from(start), f64::from(start) + f64::from(length))
        })
        .collect()
}

/// How many monitors, one after another, lie wholly before each one.
fn ranks(spans: &[(f64, f64)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|a, b| spans[*a].0.total_cmp(&spans[*b].0));
    let mut ranks = vec![0; spans.len()];
    for &at in &order {
        ranks[at] = order
            .iter()
            .filter(|&&before| spans[before].1 <= spans[at].0)
            .map(|&before| ranks[before] + 1)
            .max()
            .unwrap_or(0);
    }
    ranks
}

/// The row of each output: 0 for those with no monitor wholly above.
pub fn rows(outputs: &[Output]) -> Vec<usize> {
    ranks(&spans(outputs, true))
}

/// One rectangle per output inside `area`, in the outputs' order: all at the
/// same scale, their relative positions kept, `gap` px between neighbours and
/// the whole centred.
pub fn placed(outputs: &[Output], area: (f32, f32), gap: f32) -> Vec<Rect> {
    let across = spans(outputs, false);
    let down = spans(outputs, true);
    let (columns, rows) = (ranks(&across), ranks(&down));
    let extent = |spans: &[(f64, f64)]| {
        let start = spans.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
        let end = spans.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
        (start, end - start)
    };
    let ((left, width), (top, height)) = (extent(&across), extent(&down));
    let gap = f64::from(gap);
    let fit = |room: f32, ranks: &[usize], length: f64| {
        let gaps = gap * ranks.iter().max().copied().unwrap_or(0) as f64;
        (f64::from(room) - gaps) / length
    };
    let scale = fit(area.0, &columns, width)
        .min(fit(area.1, &rows, height))
        .clamp(0.0, MAX_SCALE);
    let mut rects: Vec<Rect> = (0..outputs.len())
        .map(|at| Rect {
            x: ((across[at].0 - left) * scale + gap * columns[at] as f64) as f32,
            y: ((down[at].0 - top) * scale + gap * rows[at] as f64) as f32,
            w: ((across[at].1 - across[at].0) * scale) as f32,
            h: ((down[at].1 - down[at].0) * scale) as f32,
        })
        .collect();
    let right = rects.iter().map(|r| r.x + r.w).fold(0.0, f32::max);
    let bottom = rects.iter().map(|r| r.y + r.h).fold(0.0, f32::max);
    for rect in &mut rects {
        rect.x += (area.0 - right) / 2.0;
        rect.y += (area.1 - bottom) / 2.0;
    }
    rects
}

/// The output an arrow goes to from `from`: the nearest one whose centre lies
/// that way on the desk, sideways distance counting double.
pub fn neighbour(outputs: &[Output], from: usize, arrow: ListKey) -> Option<usize> {
    let centre = |output: &Output| {
        let area = output.logical;
        (
            f64::from(area.x) + f64::from(area.w) / 2.0,
            f64::from(area.y) + f64::from(area.h) / 2.0,
        )
    };
    let here = centre(outputs.get(from)?);
    outputs
        .iter()
        .enumerate()
        .filter_map(|(at, output)| {
            let there = centre(output);
            let (dx, dy) = (there.0 - here.0, there.1 - here.1);
            let (ahead, aside) = match arrow {
                ListKey::Left => (-dx, dy),
                ListKey::Right => (dx, dy),
                ListKey::Up => (-dy, dx),
                ListKey::Down => (dy, dx),
                _ => return None,
            };
            (at != from && ahead > 0.0).then(|| (at, ahead + 2.0 * aside.abs()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(at, _)| at)
}
