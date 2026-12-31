use gpui::{AnyElement, IntoElement, ParentElement, Pixels, Styled, div, px};

use super::places::{Line, Way};

pub const MOST: usize = 5000;
pub const HIGHEST: f32 = 900.0;
const BAND: f32 = 240.0;
const FLATTEST: f32 = 3.0;
const TALLEST: f32 = 0.34;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Piece {
    pub column: usize,
    pub top: f32,
    pub height: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Fall {
    pieces: Vec<Piece>,
    width: f32,
    gap: f32,
    tall: f32,
}

impl Fall {
    pub fn new(total: usize, ratios: &[f32], columns: usize, width: f32, gap: f32) -> Self {
        let columns = columns.max(1);
        let wide = ((width - gap * (columns - 1) as f32) / columns as f32).max(1.0);
        let mut ends = vec![0.0_f32; columns];
        let pieces = (0..total.min(MOST)).map(|at| {
            let column = (0..columns).fold(0, |best, one| if ends[one] + 0.5 < ends[best] { one } else { best });
            let ratio = ratios.get(at).copied().filter(|ratio| ratio.is_finite() && *ratio > 0.0).unwrap_or(1.0);
            let piece = Piece { column, top: ends[column], height: (wide / ratio.clamp(TALLEST, FLATTEST)).min(HIGHEST) };
            ends[column] = piece.top + piece.height + gap;
            piece
        }).collect();
        Self { pieces, width: wide, gap, tall: ends.iter().fold(0.0, |tall, end| end.max(tall)) }
    }

    pub fn lines(&self) -> Vec<Line> {
        let mut bands = vec![Vec::new(); (self.tall / BAND).ceil() as usize];
        for (at, piece) in self.pieces.iter().enumerate() {
            if let Some(band) = bands.get_mut((piece.top / BAND) as usize) {
                band.push(at);
            }
        }
        bands.into_iter().map(Line::Band).collect()
    }

    pub fn hanging(&self, line: usize) -> Vec<usize> {
        let above = line as f32 * BAND;
        let first = ((above - HIGHEST).max(0.0) / BAND) as usize;
        let is_hanging = |piece: &Piece| piece.top < above && (piece.top / BAND) as usize >= first && piece.top + piece.height > above;
        self.pieces.iter().enumerate().filter(|(_, piece)| is_hanging(piece)).map(|(at, _)| at).collect()
    }

    pub fn offset(&self, at: usize) -> Option<(f32, f32)> {
        self.pieces.get(at).map(|piece| (piece.top % BAND, piece.height))
    }

    pub fn band(&self, line: usize, cells: Vec<(usize, AnyElement)>) -> AnyElement {
        let above = line as f32 * BAND;
        let height = (self.tall - above).clamp(0.0, BAND);
        div().relative().w_full().h(px(height)).children(cells.into_iter().filter_map(|(at, cell)| {
            let piece = self.pieces.get(at)?;
            let left = piece.column as f32 * (self.width + self.gap);
            Some(div().absolute().left(px(left)).top(px(piece.top - above)).w(px(self.width)).h(px(piece.height)).flex().child(cell))
        })).into_any_element()
    }

    pub fn step(&self, at: usize, way: Way) -> usize {
        let last = self.pieces.len().saturating_sub(1);
        let Some(here) = self.pieces.get(at) else { return last };
        let beside = |down: bool, from: usize| {
            let mut mates = self.pieces.iter().enumerate().filter(|(_, piece)| piece.column == here.column);
            let next = if down { mates.find(|(other, _)| *other > from) } else { mates.rfind(|(other, _)| *other < from) };
            next.map_or(from, |(other, _)| other)
        };
        match way {
            Way::Left => at.saturating_sub(1),
            Way::Right => (at + 1).min(last),
            Way::First => 0,
            Way::Last => last,
            Way::Up(by) => (0..by).fold(at, |from, _| beside(false, from)),
            Way::Down(by) => (0..by).fold(at, |from, _| beside(true, from)),
        }
    }

    pub fn is_shown(&self, at: usize, band_top: Pixels, seen: gpui::Bounds<Pixels>) -> bool {
        self.offset(at).is_some_and(|(offset, height)| {
            let top = band_top + px(offset);
            top >= seen.top() && top + px(height.min(f32::from(seen.size.height))) <= seen.bottom() + px(1.0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_piece_goes_under_the_shortest_column() {
        let fall = Fall::new(5, &[1.0, 0.5, 2.0, 1.0, 1.0], 3, 320.0, 10.0);
        assert_eq!(fall.width, 100.0);
        assert_eq!(fall.pieces.iter().map(|piece| piece.column).collect::<Vec<_>>(), [0, 1, 2, 2, 0]);
        assert_eq!(fall.pieces[3].top, 60.0);
        assert_eq!(fall.pieces[4].top, 110.0);
    }

    #[test]
    fn every_piece_is_in_the_one_band_it_starts_in() {
        let ratios: Vec<f32> = (0..200).map(|at| 0.5 + (at % 7) as f32 * 0.3).collect();
        let fall = Fall::new(200, &ratios, 4, 600.0, 8.0);
        let mut seen: Vec<usize> = fall.lines().into_iter().flat_map(|line| if let Line::Band(cells) = line { cells } else { Vec::new() }).collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..200).collect::<Vec<_>>());
    }

    #[test]
    fn a_piece_that_hangs_into_a_band_is_known_there_while_it_starts_above() {
        let fall = Fall::new(4, &[0.5, 2.0, 2.0, 2.0], 2, 610.0, 10.0);
        assert_eq!(fall.pieces[0].height, 600.0);
        assert_eq!(fall.hanging(0), Vec::<usize>::new());
        assert_eq!(fall.hanging(1), [0, 2]);
        assert_eq!(fall.hanging(2), [0]);
    }

    #[test]
    fn keys_move_along_a_column_and_stop_at_the_ends() {
        let fall = Fall::new(5, &[1.0, 0.5, 2.0, 1.0, 1.0], 3, 320.0, 10.0);
        assert_eq!(fall.step(2, Way::Down(1)), 3);
        assert_eq!(fall.step(3, Way::Up(4)), 2);
        assert_eq!(fall.step(4, Way::Down(1)), 4);
        assert_eq!((fall.step(4, Way::Right), fall.step(0, Way::Left), fall.step(2, Way::Last)), (4, 0, 4));
    }

    #[test]
    fn a_ratio_that_makes_no_sense_is_square_and_the_rest_are_kept_in_bounds() {
        let fall = Fall::new(4, &[f32::NAN, -2.0, 100.0], 1, 90.0, 0.0);
        assert_eq!(fall.pieces.iter().map(|piece| piece.height).collect::<Vec<_>>(), [90.0, 90.0, 30.0, 90.0]);
    }
}
