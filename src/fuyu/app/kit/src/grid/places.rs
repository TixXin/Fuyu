use std::{collections::HashSet, ops::Range};

use gpui::SharedString;

use crate::list::{Group, rows::span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Head(usize),
    Cells(Range<usize>),
    Band(Vec<usize>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    Head(usize),
    Cell(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Left,
    Right,
    Up(usize),
    Down(usize),
    First,
    Last,
}

pub(super) fn lines(total: usize, groups: &[Group], closed: &HashSet<SharedString>, columns: usize) -> Vec<Line> {
    let mut made = Vec::new();
    let columns = columns.clamp(1, super::MAX_COLUMNS);
    let cells = |made: &mut Vec<Line>, range: Range<usize>| {
        let end = range.end;
        made.extend(range.step_by(columns).map(|start| Line::Cells(start..start.saturating_add(columns).min(end))));
    };
    for (at, group) in groups.iter().enumerate() {
        made.push(Line::Head(at));
        if !closed.contains(&group.id) {
            cells(&mut made, span(groups, total, Some(at)));
        }
    }
    cells(&mut made, span(groups, total, None));
    made
}

pub(super) fn line_of(lines: &[Line], spot: Spot) -> Option<usize> {
    lines.iter().position(|line| match (line, spot) {
        (Line::Head(group), Spot::Head(at)) => *group == at,
        (Line::Cells(range), Spot::Cell(at)) => range.contains(&at),
        (Line::Band(cells), Spot::Cell(at)) => cells.contains(&at),
        _ => false,
    })
}

pub(super) fn column_of(lines: &[Line], spot: Spot) -> Option<usize> {
    match (lines.get(line_of(lines, spot)?)?, spot) {
        (Line::Cells(range), Spot::Cell(at)) => Some(at - range.start),
        _ => None,
    }
}

fn spot_in(line: &Line, column: usize) -> Spot {
    match line {
        Line::Head(group) => Spot::Head(*group),
        Line::Cells(range) => Spot::Cell(range.start.saturating_add(column).min(range.end - 1)),
        Line::Band(cells) => Spot::Cell(cells.first().copied().unwrap_or_default()),
    }
}

pub(super) fn step(lines: &[Line], spot: Spot, way: Way, column: usize) -> Option<Spot> {
    let last = lines.len().checked_sub(1)?;
    let Some(here) = line_of(lines, spot) else {
        return Some(spot_in(&lines[0], 0));
    };
    let cell = |line: usize, at: usize| Some(spot_in(lines.get(line)?, at));
    match way {
        Way::Up(by) => cell(here.saturating_sub(by), column),
        Way::Down(by) => cell(here.saturating_add(by).min(last), column),
        Way::First => cell(0, 0),
        Way::Last => cell(last, usize::MAX / 2),
        Way::Left | Way::Right => {
            let Spot::Cell(at) = spot else {
                return Some(spot);
            };
            let next = if way == Way::Right { Some(at + 1) } else { at.checked_sub(1) };
            let there = |at: &usize| line_of(lines, Spot::Cell(*at)).is_some();
            next.filter(there)
                .or_else(|| {
                    let mut cells = lines.iter().filter_map(|line| if let Line::Cells(range) = line { Some(range.clone()) } else { None });
                    if way == Way::Right { cells.find(|range| range.start > at).map(|range| range.start) } else { cells.rfind(|range| range.end <= at).map(|range| range.end - 1) }
                })
                .map_or(Some(spot), |at| Some(Spot::Cell(at)))
        }
    }
}

pub(super) fn first_spot(lines: &[Line]) -> Spot {
    lines.first().map_or(Spot::Cell(0), |line| spot_in(line, 0))
}

