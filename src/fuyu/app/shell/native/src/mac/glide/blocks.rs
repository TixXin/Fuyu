use std::ops::Range;

use objc2::rc::Retained;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CALayer;

use super::picture::{Pick, Picture};

const APART: f64 = 5.0;
const TALL: f64 = 40.0;
const SIGN: (f64, f64) = (90.0, 14.0);
const CELL: usize = 4;
const ALIKE: i32 = 4;
const ROOMY: f64 = 24.0;
const FILLS: f64 = 36.0;
const HOP: f64 = 0.15;
const FEW: usize = 2;
const TURN: [f64; 2] = [0.12, 0.4];
const LATE: [f64; 2] = [0.6, 0.3];
const BRIEF: [f64; 2] = [0.2, 0.2];
const OUT: [f64; 2] = [0.0, 0.35];
const IN: [f64; 2] = [0.35, 0.4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    pub(super) left: f64,
    pub(super) top: f64,
    pub(super) wide: f64,
    pub(super) high: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hold {
    Both,
    Top,
    Bottom,
}

pub(super) struct Block {
    pub(super) layer: Retained<CALayer>,
    pub(super) spot: Spot,
    hold: Hold,
    keeps_wide: bool,
    is_scaled: bool,
    sign: Vec<u8>,
}

pub(super) struct Room {
    pub(super) across: Range<usize>,
    pub(super) down: Range<usize>,
}

fn runs(whole: Range<usize>, apart: usize, is_empty: impl Fn(usize) -> bool) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for at in whole.filter(|at| !is_empty(*at)) {
        match found.last_mut() {
            Some(last) if at - last.end <= apart => last.end = at + 1,
            _ => found.push(at..at + 1),
        }
    }
    found
}

impl Block {
    pub(super) fn all(picture: &Picture, room: &Room) -> Vec<Self> {
        let scale = picture.scale;
        let dots = |points: f64| (points * scale) as usize;
        let ground = picture.dot(room.across.start, room.down.start + dots(TALL));
        let is_ground = |x, y| picture.is_like(x, y, ground);
        let rows = runs(room.down.clone(), dots(APART), |y| room.across.clone().step_by(2).all(|x| is_ground(x, y)));
        let mut found = Vec::new();
        for down in rows {
            let is_tall = down.len() >= dots(TALL);
            let apart = if is_tall { dots(APART) } else { room.across.len() };
            let hold = match (down.start <= room.down.start + 1, down.end + dots(FILLS) >= room.down.end) {
                (_, true) => Hold::Top,
                (true, false) => Hold::Bottom,
                _ => Hold::Both,
            };
            for across in runs(room.across.clone(), apart, |x| down.clone().step_by(2).all(|y| is_ground(x, y))) {
                found.push(Self::cut(picture, across, down.clone(), hold, is_tall));
            }
        }
        found
    }

    fn cut(picture: &Picture, across: Range<usize>, down: Range<usize>, hold: Hold, is_tall: bool) -> Self {
        let points = |dots: usize| dots as f64 / picture.scale;
        let rim = |side: &Range<usize>| {
            let rim = ((8.0 * picture.scale) as usize).min(side.len() / 4);
            side.start + rim..side.end - rim
        };
        let least = if is_tall { 0 } else { (ROOMY * picture.scale) as usize };
        let empty = picture.empty_column(rim(&across), &down, Pick::Longest);
        let empty = empty.filter(|empty| empty.len() >= least && picture.is_plain(empty.start.midpoint(empty.end), &down));
        let keeps_wide = empty.is_none() && !is_tall;
        let is_scaled = empty.is_none() && is_tall;
        let row = if empty.is_some() { picture.calm_row(&across, rim(&down), Pick::Last) } else { down.clone() };
        let column = empty.unwrap_or_else(|| across.clone());
        Self {
            layer: picture.piece(&across, &down, &column, &row),
            spot: Spot {
                left: points(across.start - picture.across.start),
                top: points(down.start - picture.down.start),
                wide: points(across.len()),
                high: points(down.len()),
            },
            hold,
            keeps_wide,
            is_scaled,
            sign: sign(picture, &across, &down),
        }
    }

    fn held(&self, other: &Self, spot: Spot) -> Spot {
        let high = self.spot.high;
        let spot = if self.keeps_wide || other.keeps_wide { Spot { wide: self.spot.wide, ..spot } } else { spot };
        match (self.hold, other.hold) {
            (Hold::Both, Hold::Both) => spot,
            (Hold::Top, _) | (_, Hold::Top) => Spot { high, ..spot },
            _ => Spot { top: spot.top + spot.high - high, high, ..spot },
        }
    }
}

fn sign(picture: &Picture, across: &Range<usize>, down: &Range<usize>) -> Vec<u8> {
    let cells = |points: f64| (points * picture.scale) as usize / CELL;
    let mut sign = Vec::with_capacity(cells(SIGN.0) * cells(SIGN.1));
    for y in 0..cells(SIGN.1) {
        for x in 0..cells(SIGN.0) {
            let mut sum = 0_u32;
            for dot in 0..CELL * CELL {
                let (x, y) = (across.start + x * CELL + dot % CELL, down.start + y * CELL + dot / CELL);
                sum += if across.contains(&x) && down.contains(&y) { u32::from(picture.dot(x, y)[1]) } else { 0 };
            }
            sign.push((sum / (CELL * CELL) as u32) as u8);
        }
    }
    sign
}

fn ink(sign: &[u8]) -> Vec<i32> {
    let mut seen = [0_u32; 256];
    sign.iter().for_each(|cell| seen[usize::from(*cell)] += 1);
    let ground = (0..256_i32).max_by_key(|shade| seen[*shade as usize]).unwrap_or_default();
    sign.iter().map(|cell| i32::from(*cell) - ground).collect()
}

fn is_same(one: &[u8], other: &[u8]) -> bool {
    let (one, other) = (ink(one), ink(other));
    let much = |ink: &[i32]| ink.iter().map(|cell| cell.abs()).sum::<i32>();
    let apart: i32 = one.iter().zip(&other).map(|(one, other)| (one - other).abs()).sum();
    one.len() == other.len() && apart * 10 < (much(&one) + much(&other)) * ALIKE
}

fn pairs(old: usize, new: usize, is_same: impl Fn(usize, usize) -> bool) -> Vec<(usize, usize)> {
    let mut best = vec![vec![0_usize; new + 1]; old + 1];
    for one in (0..old).rev() {
        for other in (0..new).rev() {
            best[one][other] = if is_same(one, other) { best[one + 1][other + 1] + 1 } else { best[one + 1][other].max(best[one][other + 1]) };
        }
    }
    let (mut found, mut one, mut other) = (Vec::new(), 0, 0);
    while one < old && other < new {
        if is_same(one, other) {
            found.push((one, other));
            (one, other) = (one + 1, other + 1);
        } else if best[one + 1][other] >= best[one][other + 1] {
            one += 1;
        } else {
            other += 1;
        }
    }
    let (mut all, mut last) = (Vec::new(), (0, 0));
    for next in found.into_iter().chain([(old, new)]) {
        let is_tail = next == (old, new) && old != new;
        if next.0 - last.0 == next.1 - last.1 && !is_tail {
            all.extend((last.0..next.0).zip(last.1..next.1));
        }
        if next.0 < old {
            all.push(next);
        }
        last = (next.0 + 1, next.1 + 1);
    }
    all
}

type Way = (Spot, Spot);

fn along(spot: Spot, ways: &[Way]) -> Spot {
    let Some(first) = ways.first() else { return spot };
    let near = |one: f64, other: f64| (one - other).abs() < 1.0;
    let above: Vec<_> = ways.iter().filter(|(from, _)| from.bottom() <= spot.top + 1.0).collect();
    let lowest = |side: fn(&Way) -> f64| above.iter().map(|way| side(way)).fold(f64::MIN, f64::max);
    let down = if above.is_empty() { first.1.top - first.0.top } else { lowest(|way| way.1.bottom()) - lowest(|way| way.0.bottom()) };
    let top = spot.top + down;
    if let Some((_, to)) = ways.iter().find(|(from, _)| near(from.left, spot.left) && near(from.wide, spot.wide)) {
        return Spot { left: to.left, top, wide: to.wide, ..spot };
    }
    if let Some((_, to)) = ways.iter().find(|(from, _)| near(from.left, spot.left)) {
        return Spot { left: to.left, top, ..spot };
    }
    let [from, to] = [column(ways.iter().map(|way| way.0)), column(ways.iter().map(|way| way.1))];
    Spot { left: to.0 + (spot.left - from.0) * to.1 / from.1.max(1.0), top, ..spot }
}

fn column(spots: impl Iterator<Item = Spot> + Clone) -> (f64, f64) {
    let left = spots.clone().map(|spot| spot.left).fold(f64::MAX, f64::min);
    (left, spots.map(|spot| spot.left + spot.wide).fold(f64::MIN, f64::max) - left)
}

fn without_a_crowd(pairs: Vec<(usize, usize)>, old: &[Spot], new: &[Spot]) -> Vec<(usize, usize)> {
    let (from, to) = (column(old.iter().copied()), column(new.iter().copied()));
    let share = |spot: Spot, (left, wide): (f64, f64)| (spot.left - left) / wide.max(1.0);
    let hops = |pair: &(usize, usize)| (share(old[pair.0], from) - share(new[pair.1], to)).abs() > HOP;
    if pairs.iter().filter(|pair| hops(pair)).count() <= FEW {
        return pairs;
    }
    pairs.into_iter().filter(|pair| !hops(pair)).collect()
}

pub(super) struct Move {
    pub(super) from: Spot,
    pub(super) to: Spot,
    pub(super) fade: Option<[f64; 2]>,
}

pub(super) fn moves(old: &[Block], now: &[Spot], new: &[Block], floors: [f64; 2]) -> (Vec<Move>, Vec<Move>) {
    let there: Vec<_> = new.iter().map(|block| block.spot).collect();
    let pairs = pairs(old.len(), new.len(), |one, other| is_same(&old[one].sign, &new[other].sign));
    let pairs = without_a_crowd(pairs, now, &there);
    let ways: Vec<Way> = pairs.iter().map(|(one, other)| {
        let (from, to) = (now[*one], there[*other]);
        if old[*one].hold != Hold::Top && new[*other].hold != Hold::Top {
            return (from, to);
        }
        let high = old[*one].spot.high.max(to.high);
        (Spot { high, ..from }, Spot { high, ..to })
    }).collect();
    let back: Vec<Way> = ways.iter().map(|(from, to)| (*to, *from)).collect();
    let reads_anew = |one: &Block, other: &Block| (one.keeps_wide || other.keeps_wide) && (one.spot.wide - other.spot.wide).abs() > 2.0;
    let leaving = old.iter().enumerate().map(|(at, block)| match pairs.iter().find(|pair| pair.0 == at) {
        Some((_, other)) => {
            let other = &new[*other];
            let has_more = other.hold == Hold::Top && block.spot.high > other.spot.high + 1.0;
            let fade = if reads_anew(block, other) {
                OUT
            } else if has_more {
                LATE
            } else if block.is_scaled || other.is_scaled {
                BRIEF
            } else {
                TURN
            };
            Move { from: block.held(other, now[at]), to: block.held(other, other.spot), fade: Some(fade) }
        }
        None => {
            let to = along(now[at], &ways);
            Move { from: now[at], to, fade: (to.top < floors[1]).then_some(OUT) }
        }
    });
    let coming = new.iter().enumerate().map(|(at, block)| match pairs.iter().find(|pair| pair.1 == at) {
        Some((one, _)) => Move {
            from: block.held(&old[*one], now[*one]),
            to: block.spot,
            fade: reads_anew(&old[*one], block).then_some(IN),
        },
        None => {
            let from = along(block.spot, &back);
            Move { from, to: block.spot, fade: (from.top < floors[0]).then_some(IN) }
        }
    });
    (leaving.collect(), coming.collect())
}

impl Spot {
    fn bottom(self) -> f64 {
        self.top + self.high
    }

    pub(super) fn inside(self, window: NSRect) -> NSRect {
        let bottom = window.origin.y + window.size.height - self.top - self.high;
        NSRect::new(NSPoint::new(window.origin.x + self.left, bottom), NSSize::new(self.wide, self.high))
    }

    pub(super) fn of(frame: NSRect, window: NSRect) -> Self {
        Self {
            left: frame.origin.x - window.origin.x,
            top: window.origin.y + window.size.height - frame.origin.y - frame.size.height,
            wide: frame.size.width,
            high: frame.size.height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_close_together_are_one_block() {
        let is_empty = |at: usize| matches!(at, 0..=2 | 6..=7 | 12..=19);
        assert_eq!(runs(0..24, 2, is_empty), [3..12, 20..24]);
        assert_eq!(runs(0..24, 0, is_empty), [3..6, 8..12, 20..24]);
    }

    #[test]
    fn blocks_are_paired_by_look_and_then_by_order() {
        let (old, new) = (["head", "photo", "title", "table"], ["head", "larger photo", "title", "table", "more"]);
        assert_eq!(pairs(4, 5, |one, other| old[one] == new[other]), [(0, 0), (1, 1), (2, 2), (3, 3)]);
        let new = ["head", "title", "table"];
        assert_eq!(pairs(4, 3, |one, other| old[one] == new[other]), [(0, 0), (2, 1), (3, 2)]);
        assert_eq!(pairs(0, 3, |_, _| true), []);
    }

    fn spot(left: f64, top: f64, wide: f64, high: f64) -> Spot {
        Spot { left, top, wide, high }
    }

    #[test]
    fn blocks_without_a_match_go_along_and_never_meet() {
        let ways = [
            (spot(300.0, 80.0, 700.0, 100.0), spot(280.0, 80.0, 500.0, 120.0)),
            (spot(300.0, 190.0, 340.0, 50.0), spot(280.0, 210.0, 240.0, 50.0)),
            (spot(660.0, 190.0, 340.0, 50.0), spot(280.0, 270.0, 500.0, 50.0)),
        ];
        assert_eq!(along(spot(300.0, 260.0, 60.0, 14.0), &ways), spot(280.0, 340.0, 60.0, 14.0));
        assert_eq!(along(spot(300.0, 280.0, 700.0, 50.0), &ways), spot(280.0, 360.0, 500.0, 50.0));
        assert_eq!(along(spot(650.0, 280.0, 40.0, 14.0), &ways), spot(530.0, 360.0, 40.0, 14.0));
        assert_eq!(along(spot(1.0, 2.0, 3.0, 4.0), &[]), spot(1.0, 2.0, 3.0, 4.0));
    }

    #[test]
    fn one_card_may_change_its_row_but_a_crowd_may_not() {
        let old: Vec<_> = (0..6).map(|at| spot(f64::from(at) * 100.0, 0.0, 90.0, 50.0)).collect();
        let new: Vec<_> = (0..6).map(|at| spot(f64::from(at % 5) * 100.0, f64::from(at / 5) * 60.0, 90.0, 50.0)).collect();
        let all: Vec<_> = (0..6).map(|at| (at, at)).collect();
        assert_eq!(without_a_crowd(all[5..].to_vec(), &old, &new), [(5, 5)]);
        let new: Vec<_> = (0..6).map(|at| spot(f64::from(at % 2) * 300.0, f64::from(at / 2) * 60.0, 290.0, 50.0)).collect();
        assert_eq!(without_a_crowd(all, &old, &new).first(), Some(&(0, 0)));
    }

    #[test]
    fn two_cards_with_other_words_are_not_the_same() {
        let card = |words: &[usize]| (0..100).map(|at| if words.contains(&at) { 220 } else { 40 }).collect::<Vec<u8>>();
        let words = card(&[11, 12, 13, 14, 31, 32]);
        assert!(is_same(&words, &card(&[11, 12, 13, 14, 31, 32])));
        assert!(!is_same(&words, &card(&[11, 13, 15, 17, 33, 35])));
        assert!(!is_same(&card(&[]), &card(&[])));
    }

    #[test]
    fn a_place_in_the_window_is_counted_from_its_top() {
        let window = NSRect::new(NSPoint::new(100.0, 50.0), NSSize::new(800.0, 600.0));
        let spot = Spot { left: 280.0, top: 80.0, wide: 400.0, high: 100.0 };
        let frame = spot.inside(window);
        assert_eq!(frame, NSRect::new(NSPoint::new(380.0, 470.0), NSSize::new(400.0, 100.0)));
        assert_eq!(Spot::of(frame, window), spot);
    }
}
