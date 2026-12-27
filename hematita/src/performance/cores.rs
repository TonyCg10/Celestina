//! The per-core view of the processor: one small graph per core in a grid
//! that fills the detail, as many columns as the width allows.

use celestina_paint::Theme;
use celestina_tokens::generated::size;
use celestina_ui::{view, Key, View};
use hematita_engine::publish::Kind;

use super::graph::{self, Load};

/// How many columns `count` cores take in `width`: one per three
/// extra-large control heights of room, at least one and at most one per
/// core. Eight cores in a 480 px detail read as two rows of three.
pub fn columns(width: f32, count: usize) -> usize {
    let fit = (width / (size::CONTROL_HEIGHT_XL * 3.0)).floor();
    let fit = if fit.is_finite() && fit >= 1.0 {
        fit as usize
    } else {
        1
    };
    fit.min(count).max(1)
}

/// The key of the grid.
pub fn grid_key() -> Key {
    Key::named("hematita-core-grid")
}

/// The key of the graph of core `index`.
pub fn cell_key(index: usize) -> Key {
    Key::indexed("hematita-core-cell", index as u64)
}

/// The grid of `histories` (one series per core) filling `size`, every cell
/// painted for `load` and run left by its `runs` (a step's fraction each).
pub fn grid(
    theme: &Theme,
    histories: &[Vec<f32>],
    runs: &[f32],
    load: Load,
    size: (f32, f32),
) -> View {
    let count = histories.len();
    let cols = columns(size.0, count);
    let rows = count.div_ceil(cols).max(1);
    let gap = theme.spacing.sm;
    let cell_w = ((size.0 - gap * (cols - 1) as f32) / cols as f32).max(0.0);
    let cell_h = ((size.1 - gap * (rows - 1) as f32) / rows as f32).max(0.0);
    let mut grid = view::col(grid_key()).size(size.0, size.1).gap(gap);
    for (row, chunk) in histories.chunks(cols).enumerate() {
        let mut line = view::row(Key::indexed("hematita-core-row", row as u64)).gap(gap);
        for (offset, samples) in chunk.iter().enumerate() {
            let index = row * cols + offset;
            line = line.child(graph::scrolled(
                theme,
                cell_key(index),
                samples,
                Kind::Cpu,
                load,
                (cell_w, cell_h),
                runs.get(index).copied().unwrap_or(0.0),
            ));
        }
        grid = grid.child(line);
    }
    grid
}
