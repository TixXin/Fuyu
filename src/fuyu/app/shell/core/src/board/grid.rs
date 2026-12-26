use super::{
    layout::Layout,
    size::{GAP, STEP, length},
};
use crate::pages::size::MAX_WIDTH;

pub const SMALLEST: f64 = 0.85;
pub const LARGEST: f64 = 1.2;
const ROOF: f64 = 2.0;
const COLUMNS_MOST: usize = holding(MAX_WIDTH);
const ROWS_MOST: usize = 39;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Room {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub columns: usize,
    pub rows: usize,
    pub scale: f64,
}

const fn holding(width: f64) -> usize {
    ((width / SMALLEST + GAP) / STEP) as usize
}

fn tall(rows: usize) -> f64 {
    length(rows) + ROOF
}

impl Room {
    pub fn new(width: f64, height: f64) -> Self {
        let clean = |value: f64| {
            if value.is_finite() {
                value.max(0.0)
            } else {
                0.0
            }
        };
        Self {
            width: clean(width),
            height: clean(height),
        }
    }

    pub fn less(self, height: f64) -> Self {
        Self::new(self.width, self.height - height)
    }

    fn scale(self, columns: usize, rows: usize) -> f64 {
        LARGEST
            .min(self.width / length(columns))
            .min(self.height / tall(rows))
    }

    fn score(self, columns: usize, rows: usize) -> f64 {
        let scale = self.scale(columns, rows);
        let taken = length(columns) * scale * tall(rows) * scale;
        taken / (self.width * self.height).max(1.0) - (1.0 - scale).abs()
    }
}

impl Grid {
    pub fn of(room: Room, layout: &Layout) -> Self {
        let sizes = || layout.items.iter().map(|item| item.size);
        let columns = sizes().map(|size| size.columns()).fold(2, usize::max);
        let rows = sizes().map(|size| size.rows()).fold(1, usize::max);
        Self::fitting(room, columns, rows)
    }

    pub fn fitting(room: Room, least_columns: usize, least_rows: usize) -> Self {
        let mut best = (least_columns, least_rows);
        for columns in least_columns..=COLUMNS_MOST {
            if room.scale(columns, least_rows) < SMALLEST {
                break;
            }
            for rows in least_rows..=ROWS_MOST {
                if room.scale(columns, rows) < SMALLEST {
                    break;
                }
                let is_small = room.scale(best.0, best.1) < SMALLEST;
                if is_small || room.score(columns, rows) > room.score(best.0, best.1) {
                    best = (columns, rows);
                }
            }
        }
        if room.scale(best.0, best.1) < SMALLEST {
            best = (
                holding(room.width).clamp(least_columns, COLUMNS_MOST.max(least_columns)),
                least_rows,
            );
        }
        let made = Self {
            columns: best.0,
            rows: best.1,
            scale: 1.0,
        };
        let across = made.within(Room {
            height: f64::INFINITY,
            ..room
        });
        if across.overflows(room) && room.scale(best.0, best.1) < SMALLEST {
            across
        } else {
            made.within(room)
        }
    }

    pub fn overflows(&self, room: Room) -> bool {
        tall(self.rows) * self.scale > room.height + 1.0
    }

    pub fn within(self, room: Room) -> Self {
        let scale = room.scale(self.columns, self.rows);
        Self {
            scale: if scale > 0.0 { scale } else { 1.0 },
            ..self
        }
    }

    pub fn width(&self) -> f64 {
        length(self.columns)
    }

    pub fn height(&self) -> f64 {
        length(self.rows)
    }

    pub fn page_step(&self) -> f64 {
        self.width() + GAP
    }

    pub fn slots(&self) -> impl Iterator<Item = (f64, f64)> {
        let (columns, rows) = (self.columns, self.rows);
        (0..rows).flat_map(move |row| {
            (0..columns).map(move |column| (column as f64 * STEP, row as f64 * STEP))
        })
    }
}
