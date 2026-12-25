//! Grid arithmetic: how many cells a row holds and how big a cell is, between
//! a minimum and a maximum width (Pirita's covers, Fluorita's gallery,
//! Siderita's icons, Cuprita's wallpapers). No view, no window.

/// The least columns of a grid, however narrow it is.
const MIN_COLUMNS: usize = 2;

/// How a grid lays its cells out: a cell between `min_cell` and `max_cell`
/// wide, `gap` between cells and between rows, `aspect` = width ÷ height (1 is
/// square).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLayout {
    pub min_cell: f32,
    pub max_cell: f32,
    pub gap: f32,
    pub aspect: f32,
}

impl GridLayout {
    /// How many cells fit a row `width` px wide: `max(2, floor((width + gap)
    /// / (min_cell + gap)))`. A column enters as soon as it fits at the minimum.
    pub fn columns(&self, width: f32) -> usize {
        let per = self.min_cell.max(0.0) + self.gap.max(0.0);
        if !width.is_finite() || per <= 0.0 {
            return MIN_COLUMNS;
        }
        let fit = ((width.max(0.0) + self.gap.max(0.0)) / per).floor() as usize;
        fit.max(MIN_COLUMNS)
    }

    /// A cell's (width, height) in a row `width` px wide: the columns share
    /// the width less their gaps, to a whole pixel, and a cell never passes
    /// `max_cell`. The cells fill the row except when held at the maximum,
    /// which only happens at two columns.
    pub fn cell_size(&self, width: f32) -> (f32, f32) {
        let cols = self.columns(width) as f32;
        let gap = self.gap.max(0.0);
        let w = ((width.max(0.0) - gap * (cols - 1.0)) / cols)
            .floor()
            .max(0.0)
            .min(self.max_cell.max(0.0));
        let aspect = if self.aspect.is_finite() && self.aspect > 0.0 {
            self.aspect
        } else {
            1.0
        };
        (w, (w / aspect).round())
    }

    /// A row's height with the gap under it: what a list of rows scrolls by.
    pub fn row_height(&self, width: f32) -> f32 {
        self.cell_size(width).1 + self.gap.max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUTS: [GridLayout; 4] = [
        GridLayout {
            min_cell: 160.0,
            max_cell: 220.0,
            gap: 12.0,
            aspect: 2.0 / 3.0,
        },
        GridLayout {
            min_cell: 170.0,
            max_cell: 240.0,
            gap: 8.0,
            aspect: 1.0,
        },
        GridLayout {
            min_cell: 104.0,
            max_cell: 144.0,
            gap: 0.0,
            aspect: 104.0 / 132.0,
        },
        GridLayout {
            min_cell: 176.0,
            max_cell: 260.0,
            gap: 8.0,
            aspect: 16.0 / 9.0,
        },
    ];

    #[test]
    fn grid_cells_fill_the_row_between_min_and_max() {
        for layout in LAYOUTS {
            for width in (400..=3000).step_by(7) {
                let width = width as f32;
                let n = layout.columns(width) as f32;
                let (w, _) = layout.cell_size(width);
                assert!(
                    layout.min_cell <= w && w <= layout.max_cell,
                    "{layout:?} at {width}: cell {w} out of range"
                );
                let used = n * w + (n - 1.0) * layout.gap;
                assert!(
                    w == layout.max_cell || used >= width - n,
                    "{layout:?} at {width}: {n} cells of {w} leave {} px",
                    width - used
                );
            }
        }
    }

    #[test]
    fn grid_at_two_columns_holds_at_max() {
        let (w, h) = LAYOUTS[0].cell_size(480.0);
        assert_eq!(LAYOUTS[0].columns(480.0), 2);
        assert_eq!(w, 220.0);
        assert_eq!(h, (220.0f32 * 1.5).round());
    }

    #[test]
    fn a_column_enters_as_soon_as_it_fits_at_the_minimum() {
        let pirita = LAYOUTS[0];
        assert_eq!(pirita.columns(3.0 * 160.0 + 2.0 * 12.0), 3);
        assert_eq!(pirita.columns(3.0 * 160.0 + 2.0 * 12.0 - 1.0), 2);
        assert_eq!(pirita.columns(f32::NAN), 2);
    }
}
