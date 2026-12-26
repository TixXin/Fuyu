use super::{
    grid::Grid,
    layout::{Item, Layout},
    size::{STEP, WidgetSize, length},
};

const ROWS_FIRST: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub column: usize,
    pub row: usize,
    pub columns: usize,
    pub rows: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub grid: Grid,
    pub cells: Vec<Cell>,
}

impl Cell {
    fn right(&self) -> usize {
        self.column + self.columns
    }

    fn bottom(&self) -> usize {
        self.row + self.rows
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.column < other.right()
            && other.column < self.right()
            && self.row < other.bottom()
            && other.row < self.bottom()
    }

    fn crosses(&self, page: usize) -> bool {
        self.columns <= page && self.column / page != (self.right() - 1) / page
    }

    pub fn frame(&self) -> Frame {
        Frame {
            left: self.column as f64 * STEP,
            top: self.row as f64 * STEP,
            width: length(self.columns),
            height: length(self.rows),
        }
    }
}

fn right_of(cells: &[Cell]) -> usize {
    cells.iter().map(Cell::right).max().unwrap_or(0)
}

fn first_fit(taken: &[Cell], size: WidgetSize, from: usize, rows: usize, page: usize) -> Cell {
    let deepest = rows.saturating_sub(size.rows());
    let mut column = from;
    loop {
        for row in 0..=deepest {
            let cell = Cell {
                column,
                row,
                columns: size.columns(),
                rows: size.rows(),
            };
            if !cell.crosses(page) && !taken.iter().any(|other| cell.overlaps(other)) {
                return cell;
            }
        }
        column += 1;
    }
}

fn flow(items: &[Item], rows: usize, page: usize) -> Vec<Cell> {
    let mut taken = Vec::with_capacity(items.len());
    let mut from = 0;
    for item in items {
        if item.new_page {
            from = from.max(right_of(&taken).div_ceil(page) * page);
        }
        taken.push(first_fit(&taken, item.size, from, rows, page));
    }
    taken
}

fn compact(items: &[Item], rows: usize, page: usize) -> Vec<Cell> {
    let tallest = items.iter().map(|item| item.size.rows()).max().unwrap_or(1);
    (ROWS_FIRST.max(tallest)..rows)
        .map(|tried| flow(items, tried, page))
        .find(|cells| right_of(cells) <= page)
        .unwrap_or_else(|| flow(items, rows, page))
}

impl Plan {
    pub fn of(layout: &Layout, grid: Grid) -> Self {
        Self {
            cells: compact(&layout.items, grid.rows, grid.columns.max(1)),
            grid,
        }
    }

    pub fn pages(&self) -> usize {
        right_of(&self.cells).div_ceil(self.grid.columns.max(1))
    }

    pub fn page_of(&self, index: usize) -> usize {
        self.cells[index].column / self.grid.columns.max(1)
    }

    pub fn on_page(&self, page: usize) -> impl Iterator<Item = usize> {
        (0..self.cells.len()).filter(move |index| self.page_of(*index) == page)
    }

    pub fn frame(&self, index: usize) -> Frame {
        let whole = self.cells[index].frame();
        Frame {
            left: whole.left - self.page_of(index) as f64 * self.grid.page_step(),
            ..whole
        }
    }

    pub fn insert_at(&self, x: f64, y: f64) -> usize {
        for (index, cell) in self.cells.iter().enumerate() {
            let frame = cell.frame();
            let in_column = x >= frame.left && x < frame.left + frame.width;
            if in_column && y >= frame.top && y < frame.top + frame.height {
                return index + usize::from(x >= frame.left + frame.width / 2.0);
            }
            if x < frame.left || (in_column && y < frame.top) {
                return index;
            }
        }
        self.cells.len()
    }

    pub fn beside(&self, index: usize, way: Way) -> Option<usize> {
        let from = *self.cells.get(index)?;
        let off = |cell: &Cell| match way {
            Way::Left | Way::Right => (
                cell.row.max(from.row) >= cell.bottom().min(from.bottom()),
                cell.row.abs_diff(from.row),
            ),
            Way::Up | Way::Down => (
                cell.column.max(from.column) >= cell.right().min(from.right()),
                cell.column.abs_diff(from.column),
            ),
        };
        let ahead = |at: usize| {
            let cell = &self.cells[at];
            let is_here = self.page_of(at) == self.page_of(index);
            match way {
                Way::Left => (cell.right() <= from.column).then(|| from.column - cell.right()),
                Way::Right => (cell.column >= from.right()).then(|| cell.column - from.right()),
                Way::Up => (is_here && cell.bottom() <= from.row).then(|| from.row - cell.bottom()),
                Way::Down => {
                    (is_here && cell.row >= from.bottom()).then(|| cell.row - from.bottom())
                }
            }
        };
        (0..self.cells.len())
            .filter_map(|at| Some((ahead(at)?, off(&self.cells[at]), at)))
            .min()
            .map(|(_, _, at)| at)
    }
}
